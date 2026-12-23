//! Steganos: hide encrypted text in the lowest bit of a picture's colours.
//!
//! The first pixel holds the direction and the [`Level`]. From there each character takes
//! three pixels: eight bits for the character, and a ninth that marks the last one.

use crate::key::Key;
use crate::text::{decode, encode, shift, sign, unshift, unwrap_signed};
use crate::{Error, Result};

/// What marks a picture as Steganos', and a key as the right one.
///
/// The original's are private, so the app gets them when it is built.
#[derive(Debug, Clone, Copy)]
pub struct Signature<'a> {
    /// Encrypted along with the text, before and after it.
    pub text: &'a str,
    /// Written ahead of it, not encrypted.
    pub prefix: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The key is stored in the picture, so anyone with the app can read the text.
    KeyInside,
    /// The key isn't stored. A wrong one gives garbled text.
    Unchecked,
    /// The key isn't stored. A wrong one is refused.
    Checked,
}

/// RGB or RGBA pixels, `channels` bytes each. Transparency is never changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
}

/// Where each pixel after the first is, going down the columns or along the rows.
#[derive(Clone)]
struct Walk {
    shape: Shape,
    vertical: bool,
    major: usize,
    minor: usize,
}

impl Walk {
    fn new(shape: Shape, vertical: bool) -> Self {
        Walk { shape, vertical, major: 0, minor: 1 }
    }
}

impl Iterator for Walk {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let Shape { width, height, channels } = self.shape;
        let (majors, minors) = if self.vertical { (width, height) } else { (height, width) };
        if self.minor >= minors {
            (self.major, self.minor) = (self.major + 1, 0);
        }
        if self.major >= majors {
            return None;
        }
        let (x, y) = if self.vertical { (self.major, self.minor) } else { (self.minor, self.major) };
        self.minor += 1;
        Some((y * width + x) * channels)
    }
}

fn check(pixels: &[u8], shape: Shape) {
    assert!(matches!(shape.channels, 3 | 4));
    assert_eq!(pixels.len(), shape.width * shape.height * shape.channels);
}

fn write(pixels: &mut [u8], walk: &mut Walk, bytes: &[u8]) {
    for (i, &byte) in bytes.iter().enumerate() {
        let bits = u16::from(byte) << 1 | u16::from(i + 1 == bytes.len());
        for part in [6, 3, 0] {
            let at = walk.next().expect("the size was checked");
            for (c, value) in pixels[at..at + 3].iter_mut().enumerate() {
                *value = *value & !1 | (bits >> (part + 2 - c)) as u8 & 1;
            }
        }
    }
}

/// The next character, and whether it is the last.
fn read(pixels: &[u8], walk: &mut Walk) -> Option<(u8, bool)> {
    let mut bits = 0u16;
    for _ in 0..3 {
        let at = walk.next()?;
        for &value in &pixels[at..at + 3] {
            bits = bits << 1 | u16::from(value & 1);
        }
    }
    Some(((bits >> 1) as u8, bits & 1 == 1))
}

/// How many bytes of text a picture holds. Plain English is one byte per character.
pub fn capacity(shape: Shape, key: &Key, level: Level, signature: Signature) -> usize {
    let stored_key = if level == Level::KeyInside { key.listed().len() } else { 0 };
    ((shape.width * shape.height).saturating_sub(1) / 3)
        .saturating_sub(stored_key + signature.prefix.len() + 2 * signature.text.len() + 2)
}

/// How many bytes a text takes up.
pub fn size(text: &str) -> usize {
    encode(text).map_or(text.len(), |bytes| bytes.len())
}

/// Hide `text`. `vertical` is the direction, which Steganos picks at random.
pub fn hide(
    pixels: &mut [u8],
    shape: Shape,
    text: &str,
    key: &Key,
    level: Level,
    signature: Signature,
    vertical: bool,
) -> Result<()> {
    check(pixels, shape);
    let text = encode(text)?;
    let available = capacity(shape, key, level, signature);
    if text.len() > available {
        return Err(Error::TooLong { needed: text.len(), available });
    }
    let mut message = sign(&text, signature.text);
    shift(&mut message, key.values());
    message.splice(0..0, signature.prefix.bytes());

    let flags = [!vertical, level != Level::KeyInside, level == Level::Checked];
    for (value, flag) in pixels.iter_mut().zip(flags) {
        *value = *value & !1 | u8::from(flag);
    }
    let mut walk = Walk::new(shape, vertical);
    if level == Level::KeyInside {
        write(pixels, &mut walk, key.listed().as_bytes());
    }
    write(pixels, &mut walk, &message);
    Ok(())
}

/// Hidden text that was found but not yet decrypted.
#[derive(Debug, Clone)]
pub struct Found {
    pub level: Level,
    key: Option<Key>,
    message: Vec<u8>,
}

/// Look for text hidden by Steganos. Gives up within a few pixels if there is none.
pub fn find(pixels: &[u8], shape: Shape, signature: Signature) -> Result<Found> {
    check(pixels, shape);
    let [direction, first, second, ..] = *pixels else { return Err(Error::NotSteganos) };
    let level = match (first & 1, second & 1) {
        (0, 0) => Level::KeyInside,
        (1, 0) => Level::Unchecked,
        (1, _) => Level::Checked,
        _ => return Err(Error::NotSteganos),
    };
    let mut walk = Walk::new(shape, direction & 1 == 0);

    let mut key = None;
    if level == Level::KeyInside {
        let mut list = String::from("[");
        loop {
            let (byte, last) = read(pixels, &mut walk).ok_or(Error::NotSteganos)?;
            if !(byte.is_ascii_digit() || byte == b',') {
                return Err(Error::NotSteganos);
            }
            list.push(byte as char);
            if last {
                break;
            }
        }
        list.push(']');
        key = Some(Key::parse(&list).map_err(|_| Error::NotSteganos)?);
    }

    for expected in signature.prefix.bytes() {
        if read(pixels, &mut walk) != Some((expected, false)) {
            return Err(Error::NotSteganos);
        }
    }
    let mut message = Vec::new();
    while let Some((byte, last)) = read(pixels, &mut walk) {
        message.push(byte);
        if last {
            break;
        }
    }
    Ok(Found { level, key, message })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revealed {
    pub text: String,
    /// The signature came out right, so the key is.
    pub verified: bool,
}

impl Found {
    /// Decrypt with `key`, or with the key in the picture if there is one.
    pub fn reveal(self, key: Option<&Key>, signature: Signature) -> Result<Revealed> {
        let key = self.key.as_ref().or(key).ok_or(Error::KeyNeeded)?;
        let mut message = self.message;
        unshift(&mut message, key.values());
        if let Some(text) = unwrap_signed(&message, &[signature.text]) {
            return Ok(Revealed { text: decode(text), verified: true });
        }
        if self.level == Level::Checked {
            return Err(Error::WrongKey);
        }
        let ends = signature.text.len() + 1;
        let text = message.get(ends..message.len().saturating_sub(ends)).unwrap_or_default();
        Ok(Revealed { text: decode(text.to_vec()), verified: false })
    }
}
