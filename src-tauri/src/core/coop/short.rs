//! The short code a host reads out to a friend: `KHQ-4MP-2X1`.
//!
//! Nine characters, each worth 5 bits. The first three are the room, which
//! the server draws. The next five are the secret, which this PC draws and
//! only the two PCs ever know. The last is worked out from the other eight,
//! so a typing mistake is caught here and costs the host no code.
//!
//! Neither type is `Debug`, as they hold the secret.

/// Without I, L, O and U, which are read as 1, 1, 0 and V.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const LENGTH: usize = 9;

/// The highest room there is: 15 bits.
pub const ROOMS: u16 = 32767;

#[derive(Clone, PartialEq, Eq)]
pub struct Short {
    pub room: u16,
    /// Five characters of the alphabet.
    secret: [u8; 5],
}

/// Windows couldn't make a random number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoRandom;

/// Why a typed code can't be right.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mistyped {
    Length,
    Character,
    /// The last character doesn't fit the others.
    Check,
}

impl Short {
    /// A code for `room` with a new secret.
    pub fn new(room: u16) -> Result<Short, NoRandom> {
        let mut drawn = [0; 5];
        getrandom::fill(&mut drawn).map_err(|_| NoRandom)?;
        // 256 is a multiple of 32, so every character is as likely.
        Ok(Short { room, secret: drawn.map(|byte| character(u16::from(byte))) })
    }

    /// The code in `typed`, whatever its case, spaces and dashes.
    pub fn read(typed: &str) -> Result<Short, Mistyped> {
        let mut values = [0; LENGTH];
        let mut length = 0;
        for typed in typed.chars().filter(|c| !c.is_whitespace() && !dash(*c)) {
            let value = value(typed).ok_or(Mistyped::Character)?;
            *values.get_mut(length).ok_or(Mistyped::Length)? = value;
            length += 1;
        }
        if length < LENGTH {
            return Err(Mistyped::Length);
        }
        let [a, b, c, secret @ .., last] = values;
        let short = Short { room: a << 10 | b << 5 | c, secret: secret.map(character) };
        if short.check() == character(last) { Ok(short) } else { Err(Mistyped::Check) }
    }

    /// As it is shown and read out.
    pub fn show(&self) -> String {
        let [a, b, c] = self.room_characters();
        let [d, e, f, g, h] = self.secret;
        [a, b, c, b'-', d, e, f, b'-', g, h, self.check()].map(char::from).iter().collect()
    }

    /// What the key exchange is about.
    pub(super) fn secret(&self) -> &[u8; 5] {
        &self.secret
    }

    fn room_characters(&self) -> [u8; 3] {
        [self.room >> 10, self.room >> 5, self.room].map(character)
    }

    /// The sum of 2^i times character i, in the field of 32 made with
    /// x^5 + x^3 + 1. Any one wrong character and any two swapped change it.
    fn check(&self) -> u8 {
        let mut sum = 0;
        // From the last to the first, doubling once more for each.
        for character in self.room_characters().iter().chain(&self.secret).rev() {
            sum = double(sum ^ value(char::from(*character)).unwrap_or_default());
        }
        character(sum)
    }
}

/// Whether `text` holds one of the long codes instead, which the same field
/// takes.
pub fn is_long(text: &str) -> bool {
    text.contains(super::code::PREFIX)
}

fn character(value: u16) -> u8 {
    let [low, _] = value.to_le_bytes();
    // Never missing: the mask keeps it under 32.
    ALPHABET.get(usize::from(low & 31)).copied().unwrap_or(b'0')
}

fn value(typed: char) -> Option<u16> {
    let known = match typed.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        'U' => 'V',
        other => other,
    };
    ALPHABET.iter().position(|c| char::from(*c) == known).and_then(|at| u16::try_from(at).ok())
}

/// The dashes a chat or a phone's keyboard may put for the plain one.
fn dash(c: char) -> bool {
    matches!(c, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}')
}

fn double(value: u16) -> u16 {
    let twice = value << 1;
    if twice & 32 == 0 { twice } else { twice ^ 0b101001 }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::super::Chance;
    use super::*;

    /// Every single wrong character and every swap of two is caught, for a
    /// few hundred codes.
    #[test]
    fn a_typing_mistake_is_caught() {
        let mut chance = Chance(9);
        let mut tried = 0;
        for _ in 0..300 {
            let room = (chance.next() % 32768) as u16;
            let secret = std::array::from_fn(|_| ALPHABET[(chance.next() % 32) as usize]);
            let right: Vec<u8> = Short { room, secret }.show().bytes().filter(|c| *c != b'-').collect();
            let refused = |typed: &[u8]| Short::read(std::str::from_utf8(typed).unwrap()).err() == Some(Mistyped::Check);
            for at in 0..LENGTH {
                for other in ALPHABET.iter().filter(|c| **c != right[at]) {
                    let mut wrong = right.clone();
                    wrong[at] = *other;
                    assert!(refused(&wrong), "{room} with {at} changed");
                    tried += 1;
                }
                for with in at + 1..LENGTH {
                    if right[at] != right[with] {
                        let mut wrong = right.clone();
                        wrong.swap(at, with);
                        assert!(refused(&wrong), "{room} with {at} and {with} swapped");
                        tried += 1;
                    }
                }
            }
        }
        assert!(tried > 90_000, "{tried}");
    }

    #[test]
    fn a_new_code_reads_back_and_is_never_the_same() {
        let mut seen = std::collections::HashSet::new();
        for room in [0, 1, 20023, ROOMS] {
            for _ in 0..200 {
                let short = Short::new(room).unwrap();
                assert!(Short::read(&short.show()).is_ok_and(|read| read == short));
                seen.insert(short.show());
            }
        }
        // 800 draws of 33 million a room: one double would be odd, three a fault.
        assert!(seen.len() > 797, "{}", seen.len());
    }

    #[test]
    fn the_dashes_and_spaces_of_a_chat_are_ignored() {
        for typed in ["KHQ\u{2013}4MP\u{2014}2X1", "KHQ\u{a0}4MP\u{2212}2X1\r\n", "\tkhq4mp2x1"] {
            assert!(Short::read(typed).is_ok_and(|read| read.show() == "KHQ-4MP-2X1"));
        }
        assert!(Short::read(&"K".repeat(1 << 20)).err() == Some(Mistyped::Length));
        assert!(is_long("Here: omoio1-AQE"));
        assert!(!is_long("KHQ-4MP-2X1"));
    }
}
