//! Omoio's own drawings of the buttons a player can press: on an Xbox, a
//! PlayStation and a Switch controller, on one Omoio doesn't know, and on the
//! keyboard and mouse. Every shape is drawn here, as paths. No font, logo or
//! artwork is used. A cross, a circle or a letter stands here only to name a
//! button.
//!
//! One list of paths gives both the picture the game's page shows (`svg`) and
//! the pixels painted into a game's own sheets (`raster`), so the two are
//! always the same drawing. No I/O.

use std::fmt::Write;

pub type Colour = [u8; 3];

const FACE: Colour = [0x17, 0x1c, 0x28];
/// Around every sign, and what a pixel next to one fades to.
pub const RIM: Colour = [0xaa, 0xb3, 0xc5];
const INK: Colour = [0xf4, 0xf7, 0xfc];

/// How high every symbol is. The widths differ.
pub const HEIGHT: f32 = 64.0;

type Point = (f32, f32);

#[derive(Debug, Clone, PartialEq)]
enum Step {
    To(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

/// Lines and curves, one after the other.
#[derive(Debug, Clone, PartialEq, Default)]
struct Path(Vec<Step>);

#[derive(Debug, Clone, PartialEq)]
struct Part {
    path: Path,
    colour: Colour,
    /// How thick a round pen draws it, or `None` when it is filled.
    pen: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub width: f32,
    parts: Vec<Part>,
    /// The sign's own plate, which `in_ink` leaves out. None for a drawing
    /// that says nothing without its outline, such as a mouse.
    plate: usize,
}

/// How much of a quarter circle's radius a curve's handles are long.
const ROUND: f32 = 0.5523;

impl Path {
    /// From the short form SVG has, with only the capital M, L, C and Z.
    fn read(text: &str) -> Path {
        let mut steps = Vec::new();
        for piece in text.split_inclusive(|c: char| c.is_ascii_alphabetic()).collect::<Vec<_>>().windows(2) {
            let numbers: Vec<f32> = piece[1]
                .trim_end_matches(|c: char| c.is_ascii_alphabetic())
                .split_whitespace()
                .filter_map(|number| number.parse().ok())
                .collect();
            let points: Vec<Point> = numbers.chunks_exact(2).map(|pair| (pair[0], pair[1])).collect();
            match (piece[0].chars().last(), &points[..]) {
                (Some('M'), [at]) => steps.push(Step::To(*at)),
                (Some('L'), [at]) => steps.push(Step::Line(*at)),
                (Some('C'), [a, b, at]) => steps.push(Step::Curve(*a, *b, *at)),
                _ => steps.push(Step::Close),
            }
        }
        if text.ends_with('Z') {
            steps.push(Step::Close);
        }
        Path(steps)
    }

    fn circle(x: f32, y: f32, r: f32) -> Path {
        let k = r * ROUND;
        Path(vec![
            Step::To((x - r, y)),
            Step::Curve((x - r, y - k), (x - k, y - r), (x, y - r)),
            Step::Curve((x + k, y - r), (x + r, y - k), (x + r, y)),
            Step::Curve((x + r, y + k), (x + k, y + r), (x, y + r)),
            Step::Curve((x - k, y + r), (x - r, y + k), (x - r, y)),
            Step::Close,
        ])
    }

    /// A box with its corners rounded: top left, top right, bottom right and
    /// bottom left.
    fn boxed(x: f32, y: f32, w: f32, h: f32, [a, b, c, d]: [f32; 4]) -> Path {
        let k = 1.0 - ROUND;
        let (right, low) = (x + w, y + h);
        Path(vec![
            Step::To((x + a, y)),
            Step::Line((right - b, y)),
            Step::Curve((right - b * k, y), (right, y + b * k), (right, y + b)),
            Step::Line((right, low - c)),
            Step::Curve((right, low - c * k), (right - c * k, low), (right - c, low)),
            Step::Line((x + d, low)),
            Step::Curve((x + d * k, low), (x, low - d * k), (x, low - d)),
            Step::Line((x, y + a)),
            Step::Curve((x, y + a * k), (x + a * k, y), (x + a, y)),
            Step::Close,
        ])
    }

    fn moved(&self, x: f32, y: f32, wide: f32, high: f32) -> Path {
        let at = |p: Point| (p.0 * wide + x, p.1 * high + y);
        Path(
            self.0
                .iter()
                .map(|step| match step {
                    Step::To(p) => Step::To(at(*p)),
                    Step::Line(p) => Step::Line(at(*p)),
                    Step::Curve(a, b, p) => Step::Curve(at(*a), at(*b), at(*p)),
                    Step::Close => Step::Close,
                })
                .collect(),
        )
    }

    /// As straight lines, each stretch with whether it closes.
    fn flat(&self) -> Vec<(Vec<Point>, bool)> {
        const PIECES: usize = 12;
        let mut out: Vec<(Vec<Point>, bool)> = Vec::new();
        for step in &self.0 {
            match step {
                Step::To(p) => out.push((vec![*p], false)),
                Step::Line(p) => {
                    if let Some((points, _)) = out.last_mut() {
                        points.push(*p);
                    }
                }
                Step::Curve(a, b, end) => {
                    if let Some((points, _)) = out.last_mut() {
                        let from = points[points.len() - 1];
                        for piece in 1..=PIECES {
                            let t = piece as f32 / PIECES as f32;
                            let u = 1.0 - t;
                            let [p, q, r, s] = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                            points.push((
                                p * from.0 + q * a.0 + r * b.0 + s * end.0,
                                p * from.1 + q * a.1 + r * b.1 + s * end.1,
                            ));
                        }
                    }
                }
                Step::Close => {
                    if let Some((_, closed)) = out.last_mut() {
                        *closed = true;
                    }
                }
            }
        }
        out
    }
}

/// A character on a grid 14 high, for one round pen: how wide it is and how
/// it goes. `None` for one Omoio has no drawing of.
fn glyph(character: char) -> Option<(f32, &'static str)> {
    Some(match character {
        'A' => (10.0, "M0 14L5 0L10 14M1.9 9.4L8.1 9.4"),
        'B' => (9.0, "M0 7L0 0L5 0C9.4 0 9.4 7 5 7L0 7L0 14L5.4 14C10.2 14 10.2 7 5.4 7"),
        'C' => (10.0, "M10 2.8C7.8 -1 0 -1.6 0 7C0 15.6 7.8 15 10 11.2"),
        'D' => (9.5, "M0 0L3.5 0C11.5 0 11.5 14 3.5 14L0 14Z"),
        'E' => (8.5, "M8.5 0L0 0L0 14L8.5 14M0 7L7 7"),
        'F' => (8.5, "M8.5 0L0 0L0 14M0 7L7 7"),
        'G' => (10.0, "M10 2.8C7.8 -1 0 -1.6 0 7C0 15.6 10 16 10 9.6L10 7.6L6 7.6"),
        'H' => (9.5, "M0 0L0 14M9.5 0L9.5 14M0 7L9.5 7"),
        'I' => (6.0, "M0 0L6 0M3 0L3 14M0 14L6 14"),
        'J' => (7.5, "M7.5 0L7.5 9.6C7.5 15.4 0 15.4 0 10.6"),
        'K' => (9.5, "M0 0L0 14M9 0L0 8.6M3.4 5.4L9.5 14"),
        'L' => (8.0, "M0 0L0 14L8 14"),
        'M' => (12.0, "M0 14L0 0L6 8.5L12 0L12 14"),
        'N' => (9.5, "M0 14L0 0L9.5 14L9.5 0"),
        'O' => (11.0, "M5.5 0C-1.8 0 -1.8 14 5.5 14C12.8 14 12.8 0 5.5 0Z"),
        'P' => (9.0, "M0 14L0 0L5 0C10.4 0 10.4 8 5 8L0 8"),
        'Q' => (11.0, "M5.5 0C-1.8 0 -1.8 14 5.5 14C12.8 14 12.8 0 5.5 0ZM7 10L11 15"),
        'R' => (9.5, "M0 14L0 0L5 0C10.4 0 10.4 7.6 5 7.6L0 7.6M5 7.6L9.5 14"),
        'S' => (9.5, "M9 2.2C7 -0.9 0 -0.9 0 3.5C0 8 9.5 6 9.5 10.5C9.5 15 2 15 0 11.6"),
        'T' => (10.0, "M0 0L10 0M5 0L5 14"),
        'U' => (9.5, "M0 0L0 9C0 15.7 9.5 15.7 9.5 9L9.5 0"),
        'V' => (10.0, "M0 0L5 14L10 0"),
        'W' => (14.0, "M0 0L3.5 14L7 3L10.5 14L14 0"),
        'X' => (10.0, "M0 0L10 14M10 0L0 14"),
        'Y' => (10.0, "M0 0L5 7L10 0M5 7L5 14"),
        'Z' => (9.5, "M0 0L9.5 0L0 14L9.5 14"),
        '0' => (9.0, "M4.5 0C-1.5 0 -1.5 14 4.5 14C10.5 14 10.5 0 4.5 0Z"),
        '1' => (4.0, "M0 3L4 0L4 14"),
        '2' => (9.0, "M0 3.4C1 -1.2 9 -1.2 9 4C9 7.4 4 9.5 0 14L9.3 14"),
        '3' => (9.0, "M0.5 0L8.8 0L4.4 5.6C10.4 5.6 10.4 14 4.4 14C2.4 14 0.9 13 0 11.6"),
        '4' => (9.5, "M7 14L7 0L0 10L9.5 10"),
        '5' => (9.0, "M8.3 0L1 0L0.5 6.6C3 4.6 9.2 5 9.2 9.5C9.2 14.9 2 15 0 12"),
        '6' => (9.5, "M8 0.6C2 0 0 5 0 9.5C0 15.5 9.5 15.5 9.5 9.5C9.5 4.5 1.5 4.5 0.2 8.6"),
        '7' => (9.0, "M0 0L9 0L3.3 14"),
        '8' => (9.5, "M4.75 6.6C-0.6 6.6 -0.6 0 4.75 0C10.1 0 10.1 6.6 4.75 6.6C-1.6 6.6 -1.6 14 4.75 14C11.1 14 11.1 6.6 4.75 6.6Z"),
        '9' => (9.5, "M1.5 13.4C7.5 14 9.5 9 9.5 4.5C9.5 -1.5 0 -1.5 0 4.5C0 9.5 8 9.5 9.3 5.4"),
        ' ' => (3.0, ""),
        // The letters other keyboards have a key for.
        'Å' => (10.0, "M0 14L5 3.6L10 14M1.9 10.4L8.1 10.4M5 -2.4C2.8 -2.4 2.8 1 5 1C7.2 1 7.2 -2.4 5 -2.4Z"),
        'Ä' => (10.0, "M0 14L5 2.6L10 14M1.9 10L8.1 10M2 -1.6L2.1 -1.6M8 -1.6L8.1 -1.6"),
        'À' => (10.0, "M0 14L5 2.6L10 14M1.9 10L8.1 10M3.4 -2.6L6 -0.8"),
        'Æ' => (14.5, "M0 14L6.5 0L14.5 0M7.5 0L7.5 14L14.5 14M7.5 7L13.3 7M2.8 9.4L7.5 9.4"),
        'Ø' => (11.0, "M5.5 0C-1.8 0 -1.8 14 5.5 14C12.8 14 12.8 0 5.5 0ZM10.6 -1.2L0.4 15.2"),
        'Ö' => (11.0, "M5.5 2.4C-1.8 2.4 -1.8 14 5.5 14C12.8 14 12.8 2.4 5.5 2.4ZM2.6 -1.6L2.7 -1.6M8.4 -1.6L8.5 -1.6"),
        'Ò' => (11.0, "M5.5 2.4C-1.8 2.4 -1.8 14 5.5 14C12.8 14 12.8 2.4 5.5 2.4ZM4 -2.6L6.6 -0.8"),
        'Ü' => (9.5, "M0 2.4L0 9.4C0 15.6 9.5 15.6 9.5 9.4L9.5 2.4M2 -1.6L2.1 -1.6M7.4 -1.6L7.5 -1.6"),
        'Ù' => (9.5, "M0 2.4L0 9.4C0 15.6 9.5 15.6 9.5 9.4L9.5 2.4M3.4 -2.6L6 -0.8"),
        'É' => (8.5, "M8.5 2.4L0 2.4L0 14L8.5 14M0 8.2L7 8.2M3.4 -0.8L6 -2.6"),
        'È' => (8.5, "M8.5 2.4L0 2.4L0 14L8.5 14M0 8.2L7 8.2M3 -2.6L5.6 -0.8"),
        'Ì' => (6.0, "M0 2.4L6 2.4M3 2.4L3 14M0 14L6 14M1.8 -2.6L4.4 -0.8"),
        'Ç' => (10.0, "M10 2.8C7.8 -1 0 -1.6 0 7C0 15.6 7.8 15 10 11.2M5.6 14L5.6 15.4C8 15.6 7.4 18.4 4.6 17.8"),
        'Ñ' => (9.5, "M0 14L0 2.6L9.5 14L9.5 2.6M1.6 -0.8C3.2 -3.4 5.6 0.8 7.6 -1.8"),
        'ß' | 'ẞ' => (9.0, "M0 14L0 4C0 -1.6 8 -1.6 8 3C8 5.6 4.6 5.4 4.6 7.2C10.4 7.4 10.4 14 4.4 14"),
        // And what the rest of the keys print.
        '-' | '_' => (7.0, "M0 7.5L7 7.5"),
        '=' => (8.0, "M0 5L8 5M0 10L8 10"),
        '+' => (8.0, "M0 7.5L8 7.5M4 3.5L4 11.5"),
        '*' => (8.0, "M4 2.6L4 11.4M0.2 4.8L7.8 9.2M7.8 4.8L0.2 9.2"),
        '/' => (6.0, "M6 0L0 14"),
        '\\' => (6.0, "M0 0L6 14"),
        '|' => (0.1, "M0 -1L0 15"),
        ',' => (1.5, "M1.5 13L0 17"),
        '.' => (0.1, "M0 14L0.1 14"),
        ';' => (1.5, "M1.5 13L0 17M1.4 5L1.5 5"),
        ':' => (0.1, "M0 4.5L0.1 4.5M0 12L0.1 12"),
        '\'' => (0.1, "M0 0L0 4.4"),
        '"' => (4.0, "M0 0L0 4.4M4 0L4 4.4"),
        '`' => (3.4, "M0 0L3.4 3.4"),
        '´' => (3.4, "M3.4 0L0 3.4"),
        '^' => (7.0, "M0 4.4L3.5 0L7 4.4"),
        '~' | '¨' => (9.0, "M0 8.4C2.6 3.8 6.2 11.2 9 6.6"),
        '[' => (4.0, "M4 -0.6L0 -0.6L0 14.6L4 14.6"),
        ']' => (4.0, "M0 -0.6L4 -0.6L4 14.6L0 14.6"),
        '(' => (3.6, "M3.6 -0.8C-1.2 4 -1.2 10 3.6 14.8"),
        ')' => (3.6, "M0 -0.8C4.8 4 4.8 10 0 14.8"),
        '<' => (7.5, "M7.5 2.5L0 7.5L7.5 12.5"),
        '>' => (7.5, "M0 2.5L7.5 7.5L0 12.5"),
        '#' => (10.0, "M3.4 1L1.8 13M8.2 1L6.6 13M0.4 4.8L10 4.8M0 9.4L9.6 9.4"),
        '!' => (0.1, "M0 0L0 9M0 14L0.1 14"),
        '$' => (9.5, "M9 3.2C7 0.6 0 0.6 0 4C0 8 9.5 6.4 9.5 10.2C9.5 13.8 2 13.8 0 11M4.75 -1.4L4.75 15.4"),
        '½' => (12.0, "M0 2L2.4 0L2.4 6M10.4 0L2 14M7.6 9.6C8 7.6 12 7.6 12 9.8C12 11.4 9.4 12.4 7.6 14L12 14"),
        '§' => (8.0, "M7.6 1.4C6 -1.2 0.6 -1 0.6 2C0.6 5 8 6 8 9C8 11 5.4 11.4 5.4 11.4M0.4 12.6C2 15.2 7.4 15 7.4 12C7.4 9 0 8 0 5C0 3 2.6 2.6 2.6 2.6"),
        '°' | 'º' => (5.0, "M2.5 0C-0.8 0 -0.8 5 2.5 5C5.8 5 5.8 0 2.5 0Z"),
        _ => return None,
    })
}

/// Whether Omoio can draw what a key prints.
pub fn draws(character: char) -> bool {
    glyph(character).is_some()
}

/// `text` centred on a place, `high` high and squeezed to be at most `most`
/// wide. A character there is no drawing of is left as a gap.
fn text(text: &str, (cx, cy): Point, high: f32, most: f32, pen: f32) -> Part {
    let scale = high / 14.0;
    let gap = pen / scale + 2.2;
    let letters: Vec<(f32, &str)> = text.chars().map(|c| glyph(c).unwrap_or((8.0, ""))).collect();
    let wide = letters.iter().map(|(wide, _)| wide).sum::<f32>() + gap * letters.len().saturating_sub(1) as f32;
    let across = if wide > 0.0 { scale.min((most - pen) / wide) } else { scale };
    let mut x = cx - wide * across / 2.0;
    let mut steps = Vec::new();
    for (wide, path) in letters {
        steps.extend(Path::read(path).moved(x, cy - high / 2.0, across, scale).0);
        x += (wide + gap) * across;
    }
    Part { path: Path(steps), colour: INK, pen: Some(pen) }
}

fn fill(path: Path, colour: Colour) -> Part {
    Part { path, colour, pen: None }
}

fn pen(path: &str, thick: f32, colour: Colour) -> Part {
    Part { path: Path::read(path), colour, pen: Some(thick) }
}

fn plate(width: f32, outer: Path, inner: Path, ink: Vec<Part>) -> Symbol {
    let mut parts = vec![fill(outer, RIM), fill(inner, FACE)];
    parts.extend(ink);
    Symbol { width, parts, plate: 2 }
}

fn round(ink: Vec<Part>) -> Symbol {
    plate(64.0, Path::circle(32.0, 32.0, 30.0), Path::circle(32.0, 32.0, 26.5), ink)
}

fn bumper(name: &str, left: bool) -> Symbol {
    let (outer, inner) = match left {
        true => ([22.0, 8.0, 6.0, 6.0], [19.0, 5.0, 3.0, 3.0]),
        false => ([8.0, 22.0, 6.0, 6.0], [5.0, 19.0, 3.0, 3.0]),
    };
    let ink = text(name, (if left { 41.0 } else { 39.0 }, 32.5), 22.0, 56.0, 5.6);
    plate(80.0, Path::boxed(2.0, 10.0, 76.0, 44.0, outer), Path::boxed(5.5, 13.5, 69.0, 37.0, inner), vec![ink])
}

fn trigger(name: &str, left: bool) -> Symbol {
    let (outer, inner) = match left {
        true => ([26.0, 8.0, 10.0, 14.0], [23.0, 5.0, 7.0, 11.0]),
        false => ([8.0, 26.0, 14.0, 10.0], [5.0, 23.0, 11.0, 7.0]),
    };
    let ink = text(name, (if left { 37.0 } else { 35.0 }, 34.0), 25.0, 50.0, 6.0);
    plate(72.0, Path::boxed(3.0, 2.0, 66.0, 60.0, outer), Path::boxed(6.5, 5.5, 59.0, 53.0, inner), vec![ink])
}

fn whole(mut symbol: Symbol) -> Symbol {
    symbol.plate = 0;
    symbol
}

fn stick(name: &str) -> Symbol {
    let ring = Part { path: Path::circle(32.0, 32.0, 20.5), colour: RIM, pen: Some(2.4) };
    whole(round(vec![ring, text(name, (32.0, 32.0), 18.0, 26.0, 5.0)]))
}

fn stick_way(name: &str, way: &str) -> Option<Symbol> {
    let (tip, at) = match way {
        "up" => ("M32 9L22 20L42 20Z", (32.0, 38.0)),
        "down" => ("M32 55L22 44L42 44Z", (32.0, 26.0)),
        "left" => ("M9 32L20 22L20 42Z", (38.5, 32.0)),
        "right" => ("M55 32L44 22L44 42Z", (25.5, 32.0)),
        _ => return None,
    };
    Some(whole(round(vec![fill(Path::read(tip), INK), text(name, at, 18.0, 20.0, 5.0)])))
}

fn cross_pad(ways: &[&str]) -> Symbol {
    let arm = |way: &&str| match *way {
        "up" => "M32 9L25.5 19L38.5 19Z",
        "down" => "M32 55L25.5 45L38.5 45Z",
        "left" => "M9 32L19 25.5L19 38.5Z",
        _ => "M55 32L45 25.5L45 38.5Z",
    };
    whole(plate(
        64.0,
        Path::read("M22 3L42 3L42 22L61 22L61 42L42 42L42 61L22 61L22 42L3 42L3 22L22 22Z"),
        Path::read("M25.5 6.5L38.5 6.5L38.5 25.5L57.5 25.5L57.5 38.5L38.5 38.5L38.5 57.5L25.5 57.5L25.5 38.5L6.5 38.5L6.5 25.5L25.5 25.5Z"),
        ways.iter().map(|way| fill(Path::read(arm(way)), INK)).collect(),
    ))
}

/// A controller Omoio doesn't know: its four buttons, with one filled in.
fn dots(filled: &str) -> Symbol {
    let at = [("north", 32.0, 18.5), ("east", 45.5, 32.0), ("south", 32.0, 45.5), ("west", 18.5, 32.0)];
    whole(round(
        at.iter()
            .map(|&(name, x, y)| match name == filled {
                true => fill(Path::circle(x, y, 7.6), INK),
                false => Part { path: Path::circle(x, y, 5.0), colour: RIM, pen: Some(2.6) },
            })
            .collect(),
    ))
}

fn key(width: f32, ink: Vec<Part>) -> Symbol {
    plate(
        width,
        Path::boxed(2.0, 2.0, width - 4.0, 60.0, [11.0; 4]),
        Path::boxed(5.5, 5.5, width - 11.0, 46.5, [8.0; 4]),
        ink,
    )
}

fn named_key(name: &str) -> Symbol {
    let (width, high, thick) = match name.chars().count() {
        0 | 1 => (64.0, 29.0, 6.2),
        2 => (64.0, 23.0, 5.4),
        3 => (84.0, 20.0, 4.8),
        4 => (100.0, 20.0, 4.8),
        5 => (116.0, 20.0, 4.8),
        _ => (132.0, 20.0, 4.8),
    };
    key(width, vec![text(name, (width / 2.0, 28.5), high, width - 24.0, thick)])
}

/// A key's name on two lines, for a place no wider than it is high.
fn two_lines(above: &str, below: &str) -> Symbol {
    key(64.0, vec![text(above, (32.0, 17.5), 16.0, 38.0, 4.6), text(below, (32.0, 40.0), 16.0, 38.0, 4.6)])
}

fn arrow(way: &str) -> Option<&'static str> {
    Some(match way {
        "up" => "M32 42L32 16M21 27L32 16L43 27",
        "down" => "M32 16L32 42M21 31L32 42L43 31",
        "left" => "M45 29L19 29M30 18L19 29L30 40",
        "right" => "M19 29L45 29M34 18L45 29L34 40",
        _ => return None,
    })
}

const SHIFT: &str = "M32 13L47 28L39 28L39 41L25 41L25 28L17 28Z";

/// A key with a name of its own: what stands on it, and how it is drawn where
/// it has to be as high as it is wide.
fn long_key(name: &str) -> Option<(&'static str, Symbol)> {
    let drawn = |path: &str| key(64.0, vec![pen(path, 5.0, INK)]);
    Some(match name {
        "space" => ("SPACE", drawn("M14 27L14 36L50 36L50 27")),
        "enter" => ("ENTER", drawn("M46 15L46 30L18 30M27 21L18 30L27 39")),
        "bksp" => ("BKSP", drawn("M27 16L48 16L48 40L27 40L15 28ZM31 23L41 33M41 23L31 33")),
        "l-shift" => ("L SHIFT", drawn(SHIFT)),
        // With an R beside the arrow, as both keys have the arrow.
        "r-shift" => (
            "R SHIFT",
            key(
                64.0,
                vec![
                    text("R", (18.5, 28.5), 20.0, 18.0, 4.6),
                    Part { path: Path::read(SHIFT).moved(18.0, 3.0, 0.76, 0.9), colour: INK, pen: Some(4.2) },
                ],
            ),
        ),
        "caps" => ("CAPS", two_lines("CA", "PS")),
        "home" => ("HOME", two_lines("HO", "ME")),
        "end" => ("END", named_key("END")),
        "pgup" => ("PGUP", two_lines("PG", "UP")),
        "pgdn" => ("PGDN", two_lines("PG", "DN")),
        "del" => ("DEL", named_key("DEL")),
        _ => return None,
    })
}

fn mouse(part: &str) -> Option<Symbol> {
    let body = |ink| whole(plate(64.0, Path::boxed(12.0, 2.0, 40.0, 60.0, [20.0; 4]), Path::boxed(15.5, 5.5, 33.0, 53.0, [16.5; 4]), ink));
    let mut ink = vec![pen("M16 29.5L48 29.5", 2.6, RIM), pen("M32 6L32 29", 2.6, RIM)];
    match part {
        "left" => ink.push(fill(Path::read("M30.5 7L30.5 27L17 27L17 22C17 13 23 7.5 30.5 7Z"), INK)),
        "right" => ink.push(fill(Path::read("M33.5 7L33.5 27L47 27L47 22C47 13 41 7.5 33.5 7Z"), INK)),
        "middle" => {
            ink.push(fill(Path::boxed(25.5, 9.0, 13.0, 21.0, [6.5; 4]), FACE));
            ink.push(fill(Path::boxed(27.5, 11.0, 9.0, 17.0, [4.5; 4]), INK));
        }
        "side-1" | "side-2" => ink.push(text(&part[5..], (32.0, 44.0), 17.0, 22.0, 5.0)),
        "wheel-up" => ink = vec![pen("M32 20L32 44", 6.0, INK), pen("M23 28L32 19L41 28", 6.0, INK)],
        "wheel-down" => ink = vec![pen("M32 20L32 44", 6.0, INK), pen("M23 36L32 45L41 36", 6.0, INK)],
        _ => return None,
    }
    Some(body(ink))
}

/// The mouse moving: a small mouse with an arrow beside it for each way.
fn mouse_moves(ways: &[&str]) -> Symbol {
    let mut parts = vec![
        fill(Path::boxed(20.0, 14.0, 24.0, 36.0, [12.0; 4]), RIM),
        fill(Path::boxed(23.0, 17.0, 18.0, 30.0, [9.0; 4]), FACE),
        pen("M32 18L32 28", 2.4, RIM),
    ];
    for way in ways {
        let tip = Path::read(match *way {
            "up" => "M32 3L26 10L38 10Z",
            "down" => "M32 61L26 54L38 54Z",
            "left" => "M6 32L14 26L14 38Z",
            _ => "M58 32L50 26L50 38Z",
        });
        parts.push(Part { path: tip.clone(), colour: FACE, pen: Some(5.0) });
        parts.push(fill(tip, INK));
    }
    Symbol { width: 64.0, parts, plate: 0 }
}

/// Four small keys as they lie on the keyboard: one above, three below. Each
/// is what its key prints, or the way an arrow key points.
fn cluster(up: &str, left: &str, down: &str, right: &str) -> Symbol {
    let mut parts = Vec::new();
    for ((x, y), cap) in [((32.0, 2.0), up), ((2.0, 33.0), left), ((32.0, 33.0), down), ((62.0, 33.0), right)] {
        parts.push(fill(Path::boxed(x, y, 28.0, 29.0, [6.0; 4]), RIM));
        parts.push(fill(Path::boxed(x + 2.0, y + 2.0, 24.0, 22.0, [4.5; 4]), FACE));
        if let Some(path) = arrow(cap) {
            let path = Path::read(path).moved(x + 14.0 - 32.0 * 0.4, y + 12.0 - 29.0 * 0.4, 0.4, 0.4);
            parts.push(Part { path, colour: INK, pen: Some(3.6) });
        } else if cap.chars().count() == 1 {
            parts.push(text(cap, (x + 14.0, y + 12.5), 12.9, 21.0, 3.8));
        }
    }
    Symbol { width: 92.0, parts, plate: 0 }
}

const WAYS: [&str; 4] = ["up", "left", "down", "right"];

/// The symbol called `name`, a word a button's name gives (`game_buttons`).
/// With `square` it is for a place about as wide as it is high, where a key
/// with a long name has a drawing of its own. A name that isn't known is
/// written on a key, as much of it as fits, so a button always has a sign
/// that can be read.
pub fn symbol(name: &str, square: bool) -> Symbol {
    known(name, square).unwrap_or_else(|| {
        let written: String = name.trim_start_matches("key-").to_uppercase().chars().filter(|c| draws(*c)).take(7).collect();
        named_key(&written)
    })
}

fn known(name: &str, square: bool) -> Option<Symbol> {
    let (kind, rest) = name.split_once('-')?;
    let of = |left: [&str; 3], right: [&str; 3]| {
        left.contains(&rest).then_some(true).or_else(|| right.contains(&rest).then_some(false))
    };
    Some(match kind {
        "round" => round(vec![text(&rest.to_uppercase(), (32.0, 32.0), 30.0, 34.0, 6.4)]),
        "shape" => round(vec![match rest {
            "cross" => pen("M21.5 21.5L42.5 42.5M42.5 21.5L21.5 42.5", 6.0, INK),
            "circle" => Part { path: Path::circle(32.0, 32.0, 12.5), colour: INK, pen: Some(6.0) },
            "square" => pen("M21 21L43 21L43 43L21 43Z", 6.0, INK),
            "triangle" => pen("M32 17.5L46 41.5L18 41.5Z", 6.0, INK),
            _ => return None,
        }]),
        "dots" => dots(rest),
        "bumper" => bumper(&rest.to_uppercase(), of(["lb", "l1", "l"], ["rb", "r1", "r"])?),
        "trigger" => trigger(&rest.to_uppercase(), of(["lt", "l2", "zl"], ["rt", "r2", "zr"])?),
        "stick" => match rest.split_once('-') {
            Some((stick, way)) => stick_way(&stick.to_uppercase(), way)?,
            None => stick(&rest.to_uppercase()),
        },
        "dpad" if rest == "all" => cross_pad(&WAYS),
        "dpad" => cross_pad(&[WAYS.into_iter().find(|way| *way == rest)?]),
        "small" => round(match rest {
            "menu" => vec![pen("M21 23L43 23M21 32L43 32M21 41L43 41", 4.6, INK)],
            "options" => vec![pen("M21 25L43 25M21 32L43 32M21 39L43 39", 4.0, INK)],
            "view" => vec![
                pen("M19 19L36 19L36 33L19 33Z", 4.4, INK),
                fill(Path::read("M26 28.5L47.5 28.5L47.5 47.5L26 47.5Z"), FACE),
                pen("M28 30.5L45 30.5L45 44.5L28 44.5Z", 4.4, INK),
            ],
            "share" => vec![pen("M24 38L24 44L40 44L40 38M32 38L32 20M25 26L32 19L39 26", 4.6, INK)],
            "plus" => vec![pen("M19 32L45 32M32 19L32 45", 6.4, INK)],
            "minus" => vec![pen("M19 32L45 32", 6.4, INK)],
            "home" => vec![pen("M18 32L32 19L46 32M23 30L23 44L41 44L41 30", 4.6, INK)],
            _ => return None,
        }),
        "mouse" if rest == "move" => mouse_moves(&WAYS),
        "mouse" => match rest.strip_prefix("move-") {
            Some(way) => mouse_moves(&[WAYS.into_iter().find(|each| *each == way)?]),
            None => mouse(rest)?,
        },
        "keys" => {
            let caps: Vec<&str> = rest.split('\t').collect();
            let [up, left, down, right] = caps[..] else { return None };
            cluster(up, left, down, right)
        }
        "key" => {
            if let Some((written, drawn)) = long_key(rest) {
                return Some(if square { drawn } else { named_key(written) });
            }
            if let Some(path) = rest.strip_prefix("arrow-").and_then(arrow) {
                return Some(key(64.0, vec![pen(path, 6.0, INK)]));
            }
            if let Some(on_keypad) = rest.strip_prefix("num-") {
                let on_keypad = on_keypad.to_uppercase();
                let below = if on_keypad == "ENTER" { "ENT" } else { &on_keypad };
                return Some(if square { two_lines("NUM", below) } else { named_key(&format!("NUM {below}")) });
            }
            let mut letters = rest.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) if draws(letter) => named_key(rest),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// The name of the sign for four keys, `up`, `left`, `down` and `right`.
pub fn keys_name(caps: [&str; 4]) -> String {
    format!("keys-{}", caps.join("\t"))
}

impl Symbol {
    /// The symbol as an SVG file of its own.
    pub fn svg(&self) -> String {
        let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {HEIGHT}">"#, self.width);
        let number = |value: f32| {
            let text = format!("{value:.2}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        for part in &self.parts {
            let mut path = String::new();
            let mut go = |letter: char, points: &[Point]| {
                path.push(letter);
                let numbers: Vec<String> = points.iter().flat_map(|p| [number(p.0), number(p.1)]).collect();
                path.push_str(&numbers.join(" "));
            };
            for step in &part.path.0 {
                match step {
                    Step::To(p) => go('M', &[*p]),
                    Step::Line(p) => go('L', &[*p]),
                    Step::Curve(a, b, p) => go('C', &[*a, *b, *p]),
                    Step::Close => go('Z', &[]),
                }
            }
            let [r, g, b] = part.colour;
            // Writing into a String never fails.
            let _ = match part.pen {
                None => write!(out, r##"<path fill="#{r:02x}{g:02x}{b:02x}" d="{path}"/>"##),
                Some(thick) => write!(
                    out,
                    r##"<path fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="{thick}" stroke-linecap="round" stroke-linejoin="round" d="{path}"/>"##
                ),
            };
        }
        out + "</svg>"
    }

    /// The symbol `width` by `height` pixels, as large as fits and centred.
    pub fn raster(&self, width: usize, height: usize) -> Raster {
        let scale = (width as f32 / self.width).min(height as f32 / HEIGHT);
        let left = (width as f32 - self.width * scale) / 2.0;
        let top = (height as f32 - HEIGHT * scale) / 2.0;
        self.drawn(&self.parts, None, width, height, (scale, left, top))
    }

    /// Only what stands on the symbol, in one `colour`, for a game that has a
    /// plate of its own under it. A drawing that needs its outline is left
    /// whole, in its own colours.
    pub fn in_ink(&self, colour: Colour, width: usize, height: usize) -> Raster {
        let ink = &self.parts[self.plate..];
        if self.plate == 0 {
            return self.raster(width, height);
        }
        let mut edges = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for part in ink {
            let half = part.pen.unwrap_or(0.0) / 2.0;
            for (x, y) in part.path.flat().into_iter().flat_map(|(points, _)| points) {
                edges = [edges[0].min(x - half), edges[1].min(y - half), edges[2].max(x + half), edges[3].max(y + half)];
            }
        }
        let [x0, y0, x1, y1] = edges;
        let (wide, high) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let scale = (width as f32 / wide).min(height as f32 / high);
        let left = (width as f32 - wide * scale) / 2.0 - x0 * scale;
        let top = (height as f32 - high * scale) / 2.0 - y0 * scale;
        self.drawn(ink, Some(colour), width, height, (scale, left, top))
    }

    fn drawn(&self, parts: &[Part], only: Option<Colour>, width: usize, height: usize, place: (f32, f32, f32)) -> Raster {
        let (scale, left, top) = place;
        let mut colour = vec![only.unwrap_or(RIM).map(f32::from); width * height];
        let mut covered = vec![0f32; width * height];
        for part in parts {
            let lines: Vec<(Vec<Point>, bool)> = part.path.moved(left, top, scale, scale).flat();
            // A view's upper sheet is cut out of the one behind it, which in
            // one colour would only be a blot.
            if only.is_some() && part.colour == FACE {
                let cut = coverage(&lines, None, width, height);
                covered.iter_mut().zip(cut).for_each(|(had, cut)| *had *= 1.0 - cut);
                continue;
            }
            let over = coverage(&lines, part.pen.map(|thick| thick * scale / 2.0), width, height);
            let ink = only.unwrap_or(part.colour).map(f32::from);
            for (at, over) in over.into_iter().enumerate().filter(|(_, over)| *over > 0.0) {
                for channel in 0..3 {
                    colour[at][channel] += (ink[channel] - colour[at][channel]) * over;
                }
                covered[at] += (1.0 - covered[at]) * over;
            }
        }
        Raster {
            width,
            height,
            colour: colour.into_iter().map(|pixel| pixel.map(|value| value.round() as u8)).collect(),
            covered: covered.into_iter().map(|part| (part * 255.0).round() as u8).collect(),
        }
    }
}

/// A symbol in pixels, row by row: its colour, and how much of each pixel it
/// covers.
pub struct Raster {
    pub width: usize,
    pub height: usize,
    pub colour: Vec<Colour>,
    pub covered: Vec<u8>,
}

/// How much of each pixel is inside the lines, or within `half` of them when
/// a pen that thick draws them. Each row of pixels is looked at in eight
/// places, and along those the edges are exact.
fn coverage(lines: &[(Vec<Point>, bool)], half: Option<f32>, width: usize, height: usize) -> Vec<f32> {
    const ROWS: usize = 8;
    let mut out = vec![0f32; width * height];
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for row in 0..height * ROWS {
        let y = (row as f32 + 0.5) / ROWS as f32;
        spans.clear();
        for (points, closed) in lines {
            match half {
                None => inside(points, y, &mut spans),
                Some(half) => {
                    let again = closed.then(|| (points[points.len() - 1], points[0]));
                    let single = (points.len() == 1).then(|| (points[0], points[0]));
                    let pairs = points.windows(2).map(|pair| (pair[0], pair[1]));
                    spans.extend(pairs.chain(again).chain(single).filter_map(|(a, b)| near(a, b, half, y)));
                }
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let line = &mut out[row / ROWS * width..][..width];
        let mut reached = 0f32;
        for &(from, to) in &spans {
            let (from, to) = (from.max(reached), to.min(width as f32));
            if to <= from {
                continue;
            }
            reached = to;
            for (x, pixel) in line.iter_mut().enumerate().take(to.ceil() as usize).skip(from as usize) {
                *pixel += (to.min(x as f32 + 1.0) - from.max(x as f32)) / ROWS as f32;
            }
        }
    }
    out.iter_mut().for_each(|part| *part = part.min(1.0));
    out
}

/// Where a row at `y` is inside a closed shape.
fn inside(points: &[Point], y: f32, spans: &mut Vec<(f32, f32)>) {
    let mut crossings: Vec<f32> = Vec::new();
    for (at, a) in points.iter().enumerate() {
        let b = points[(at + 1) % points.len()];
        if (a.1 <= y) != (b.1 <= y) {
            crossings.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
        }
    }
    crossings.sort_by(f32::total_cmp);
    spans.extend(crossings.chunks_exact(2).map(|pair| (pair[0], pair[1])));
}

/// Where a row at `y` is within `half` of the line from `a` to `b`. That is a
/// shape with no dents, so its two outermost edges are all there is.
fn near(a: Point, b: Point, half: f32, y: f32) -> Option<(f32, f32)> {
    if y <= a.1.min(b.1) - half || y >= a.1.max(b.1) + half {
        return None;
    }
    let mut found = (f32::MAX, f32::MIN);
    let mut reach = |x: f32| found = (found.0.min(x), found.1.max(x));
    for end in [a, b] {
        let across = half * half - (y - end.1).powi(2);
        if across >= 0.0 {
            reach(end.0 - across.sqrt());
            reach(end.0 + across.sqrt());
        }
    }
    let long = (b.0 - a.0).hypot(b.1 - a.1);
    if long > 0.0 {
        let (nx, ny) = ((a.1 - b.1) / long * half, (b.0 - a.0) / long * half);
        let corners = [(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)];
        let mut sides = Vec::with_capacity(1);
        inside(&corners, y, &mut sides);
        for (from, to) in sides {
            reach(from);
            reach(to);
        }
    }
    (found.0 <= found.1).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filled_square_covers_exactly_its_pixels() {
        let square = [(vec![(1.0, 1.0), (3.5, 1.0), (3.5, 3.0), (1.0, 3.0)], true)];
        let covered = coverage(&square, None, 5, 4);
        assert_eq!(covered[5..10], [0.0, 1.0, 1.0, 0.5, 0.0]);
        assert_eq!(covered[..5], [0.0; 5]);
        assert_eq!(covered[15..], [0.0; 5]);
    }

    #[test]
    fn a_pen_draws_as_thick_as_it_is_and_never_twice() {
        let there_and_back = [(vec![(2.0, 4.0), (8.0, 4.0), (2.0, 4.0)], false)];
        let covered = coverage(&there_and_back, Some(1.0), 10, 8);
        let down: f32 = (0..8).map(|row| covered[row * 10 + 5]).sum();
        assert!((down - 2.0).abs() < 0.01, "{down}");
        assert!(covered.iter().all(|part| (0.0..=1.0).contains(part)));
    }

    #[test]
    fn a_path_reads_back_as_it_was_written() {
        let path = Path::read("M0 14L5 -0.5C1 2 3 4 5 6ZM1 2L3 4");
        assert_eq!(path.0.len(), 6);
        assert_eq!(path.0[1], Step::Line((5.0, -0.5)));
        assert_eq!(path.0[3], Step::Close);
        assert_eq!(path.0[5], Step::Line((3.0, 4.0)));
    }

    #[test]
    fn a_name_nobody_drew_is_still_written_on_a_key() {
        assert_eq!(symbol("key-\u{416}lang", false), named_key("LANG"));
        assert!(symbol("something", true).raster(40, 40).covered.iter().any(|part| *part == 255));
    }

    #[test]
    fn a_plate_of_the_games_own_gets_only_what_stands_on_ours() {
        let dark = [40, 44, 54];
        let letter = symbol("key-e", true).in_ink(dark, 40, 40);
        assert!(letter.colour.iter().all(|pixel| *pixel == dark));
        assert!(letter.covered.iter().filter(|part| **part == 0).count() > 400, "no key around the letter");
        // Its whole height is used.
        assert!(letter.covered[..40].iter().any(|part| *part > 200));
        // A mouse is nothing without its outline.
        assert_eq!(symbol("mouse-left", true).in_ink(dark, 40, 40).colour, symbol("mouse-left", true).raster(40, 40).colour);
    }

    #[test]
    fn what_a_page_shows_is_well_formed() {
        let svg = symbol("key-space", false).svg();
        assert!(svg.starts_with("<svg xmlns") && svg.ends_with("</svg>"), "{svg}");
        assert!(svg.contains("#171c28") && !svg.contains("NaN"), "{svg}");
    }
}
