//! PicIt: turn encrypted text into a small square picture, three characters to a pixel.
//!
//! Six pixels in and beside the corners say how long the text is and which way it runs.
//! Then the whole picture is shuffled. Up to version 1.2.3 it wasn't, and those pictures
//! can be read too.

use crate::key::{Key, SeedRule, seed};
use crate::text::{decode, encode, shift, sign, unshift, unwrap_signed};
use crate::{Error, Result, mt};

const SIGNATURE: &str = "PicIt-Signature-Text-To-Insert-With-Text-And-To-Check-Correctness-Of-The-Key";
const OLDER_SIGNATURES: [&str; 3] = ["PicIt", "PicIt-Signature-Text", SIGNATURE];
const MAX_SIDE: usize = 2360;
const MARKERS: usize = 6;

/// A square RGB picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub side: usize,
    pub rgb: Vec<u8>,
}

/// The choices PicIt makes at random. Neither affects the text.
#[derive(Debug, Clone, Copy)]
pub struct Chance {
    pub vertical: bool,
    /// Fills an unused byte.
    pub filler: u8,
}

/// The width and height of the picture a text of this many bytes makes.
pub fn side_for(bytes: usize, key: &Key) -> usize {
    let signed = bytes + 2 * (SIGNATURE.len() + 1);
    let pixels = MARKERS + signed.div_ceil(3) + key.values().len().div_ceil(3);
    let root = pixels.isqrt();
    root + usize::from(root * root < pixels)
}

/// The most bytes of text that fit with this key.
pub fn capacity(key: &Key) -> usize {
    let pixels = MAX_SIDE * MAX_SIDE;
    let pixels = pixels.saturating_sub(MARKERS + key.values().len().div_ceil(3));
    (pixels * 3).min((1 << 24) - 1).saturating_sub(2 * (SIGNATURE.len() + 1))
}

/// A picture that can be read turned by a quarter, a half or three quarters.
struct View<'a> {
    rgb: &'a [u8],
    side: usize,
}

impl View<'_> {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let at = (y * self.side + x) * 3;
        [self.rgb[at], self.rgb[at + 1], self.rgb[at + 2]]
    }

    fn is_marker(&self, x: usize, y: usize) -> bool {
        is_marker(self.side, x, y)
    }
}

fn is_marker(side: usize, x: usize, y: usize) -> bool {
    let end = side - 1;
    let corner = (x == 0 || x == end) && (y == 0 || y == end);
    corner || (x, y) == (0, 1) || (x, y) == (1, 0)
}

fn number([a, b, c]: [u8; 3]) -> usize {
    usize::from(a) << 16 | usize::from(b) << 8 | usize::from(c)
}

fn number_pixel(n: usize) -> [u8; 3] {
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn text_seed(key: &Key) -> u32 {
    seed(key.values().iter().copied(), SeedRule::Average)
}

fn picture_seed(key: &Key) -> u32 {
    seed(key.values().iter().rev().copied(), SeedRule::Average)
}

/// Make a picture out of `text`.
pub fn create(text: &str, key: &Key, chance: Chance) -> Result<Picture> {
    let text = encode(text)?;
    let available = capacity(key);
    if text.len() > available {
        return Err(Error::TooLong { needed: text.len(), available });
    }
    let side = side_for(text.len(), key);
    let key = key.wrapped();
    let mut message = sign(&text, SIGNATURE);
    mt::shuffle(&mut message, text_seed(&key));
    shift(&mut message, key.values());

    let mut rgb = vec![0; side * side * 3];
    let mut put = |x: usize, y: usize, pixel: [u8; 3]| {
        let at = (y * side + x) * 3;
        rgb[at..at + 3].copy_from_slice(&pixel);
    };
    let end = side - 1;
    // 1, 1, 0 says the key isn't in the picture and must be the right one.
    put(0, 1, [1, 1, 0]);
    put(1, 0, [1, 1, 0]);
    put(0, 0, number_pixel(message.len()));
    put(end, 0, number_pixel(key.values().len()));
    put(end, end, [0, u8::from(!chance.vertical), 0]);
    // The text starts right after the first two markers.
    put(0, end, if chance.vertical { [0, chance.filler, 2] } else { [2, chance.filler, 0] });

    let turned = |major, minor| if chance.vertical { (major, minor) } else { (minor, major) };
    let places = (0..side).flat_map(|major| (0..side).map(move |minor| turned(major, minor)));
    for ((x, y), part) in places.filter(|&(x, y)| !is_marker(side, x, y)).zip(message.chunks(3)) {
        let mut pixel = [0; 3];
        pixel[..part.len()].copy_from_slice(part);
        put(x, y, pixel);
    }
    mt::shuffle(&mut rgb, picture_seed(&key));
    Ok(Picture { side, rgb })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    /// The signature came out right, so the key is. Only pictures from 1.2.3 or earlier
    /// can be read without that.
    pub verified: bool,
}

/// Read the text back, whichever way up the picture is.
pub fn read(picture: &Picture, key: &Key) -> Result<Text> {
    let side = picture.side;
    assert_eq!(picture.rgb.len(), side * side * 3);
    if side < 3 {
        return Err(Error::NotPicIt);
    }
    let key = key.wrapped();
    let mut turned = picture.rgb.clone();
    for turn in 0..4 {
        if turn > 0 {
            turned = quarter_turn(&turned, side);
        }
        let mut rgb = turned.clone();
        mt::unshuffle(&mut rgb, picture_seed(&key));
        let view = View { rgb: &rgb, side };
        if view.at(0, 1) != [1, 1, 0] || view.at(1, 0) != [1, 1, 0] {
            continue;
        }
        let end = side - 1;
        let Some(vertical) = direction(&view) else { continue };
        let length = number(view.at(0, 0));
        let mut message = collect(&view, view.at(0, end), vertical, length, false);
        if message.len() != length {
            continue;
        }
        unshift(&mut message, key.values());
        mt::unshuffle(&mut message, text_seed(&key));
        let text = unwrap_signed(&message, &OLDER_SIGNATURES).ok_or(Error::WrongKey)?;
        return Ok(Text { text: decode(text), verified: true });
    }
    Err(Error::NotPicIt)
}

fn direction(view: &View) -> Option<bool> {
    match view.at(view.side - 1, view.side - 1)[1] {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

/// Up to `length` bytes from the pixels after `start`, stopping at a black one if asked.
fn collect(view: &View, start: [u8; 3], vertical: bool, length: usize, stop_at_black: bool) -> Vec<u8> {
    let (x, y) = (usize::from(start[0]), usize::from(start[2]));
    let (major, minor) = if vertical { (x, y) } else { (y, x) };
    let side = view.side;
    let mut bytes = Vec::with_capacity(length.min(side * side * 3) + 2);
    for at in major * side + minor..side * side {
        let (x, y) = if vertical { (at / side, at % side) } else { (at % side, at / side) };
        if view.is_marker(x, y) {
            continue;
        }
        let pixel = view.at(x, y);
        if bytes.len() >= length || (stop_at_black && pixel == [0; 3]) {
            break;
        }
        bytes.extend(pixel);
    }
    bytes.truncate(length);
    bytes
}

/// Turn anticlockwise.
fn quarter_turn(rgb: &[u8], side: usize) -> Vec<u8> {
    let view = View { rgb, side };
    (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .flat_map(|(x, y)| view.at(side - 1 - y, x))
        .collect()
}

/// A picture made by PicIt 1.2.3 or earlier.
#[derive(Debug, Clone)]
pub struct Old {
    key: Option<Key>,
    checked: bool,
    message: Vec<u8>,
}

/// Recognise an old picture. Those aren't shuffled, so this needs no key.
pub fn find_old(picture: &Picture) -> Option<Old> {
    let side = picture.side;
    if side < 3 {
        return None;
    }
    let mut rgb = picture.rgb.clone();
    for turn in 0..4 {
        if turn > 0 {
            rgb = quarter_turn(&rgb, side);
        }
        let view = View { rgb: &rgb, side };
        let level = view.at(0, 1);
        if level != view.at(1, 0) || ![[0, 0, 0], [1, 0, 0], [1, 1, 0]].contains(&level) {
            continue;
        }
        let Some(vertical) = direction(&view) else { continue };
        let end = side - 1;
        let (length, key_length) = (number(view.at(0, 0)), number(view.at(end, 0)));
        if length == 0 || key_length == 0 || length.div_ceil(3) > side * side {
            continue;
        }
        let message = collect(&view, view.at(0, end), vertical, length, true);
        // The cipher never gives a zero, so one means this isn't text.
        if message.len() != length || message.contains(&0) {
            continue;
        }
        let mut key = None;
        if level == [0, 0, 0] {
            let bytes = collect(&view, view.at(end, end), vertical, key_length, false);
            let list = bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
            key = Key::parse(&format!("[{list}]")).ok();
        }
        let old = Old { key, checked: level == [1, 1, 0], message };
        // With the key at hand there's no need to guess.
        if level == [0, 0, 0] && !old.clone().read(None).is_ok_and(|text| text.verified) {
            continue;
        }
        return Some(old);
    }
    None
}

impl Old {
    pub fn needs_key(&self) -> bool {
        self.key.is_none()
    }

    pub fn read(self, key: Option<&Key>) -> Result<Text> {
        let key = self.key.as_ref().or(key).ok_or(Error::KeyNeeded)?;
        let mut message = self.message;
        unshift(&mut message, key.values());
        match unwrap_signed(&message, &OLDER_SIGNATURES) {
            Some(text) => Ok(Text { text: decode(text), verified: true }),
            None if self.checked => Err(Error::WrongKey),
            None => Ok(Text { text: decode(message), verified: false }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largest_text_fits() {
        let key = Key::parse("k").unwrap();
        assert!(side_for(capacity(&key), &key) <= MAX_SIDE);
        assert!(capacity(&key) + 2 * (SIGNATURE.len() + 1) < 1 << 24);
    }
}
