//! Text to bytes and back, and the shifting cipher Steganos and PicIt share.

use crate::{Error, Result};

/// The originals store one byte per character, wrapping whatever doesn't fit, so anything
/// outside Latin-1 came back as other letters. UTF-8 needs no bytes they can't store.
///
/// Latin-1 text is still written their way as long as it can't be mistaken for UTF-8.
pub(crate) fn encode(text: &str) -> Result<Vec<u8>> {
    if text.is_empty() {
        return Err(Error::EmptyText);
    }
    if text.contains('\0') {
        return Err(Error::NulInText);
    }
    if !text.is_ascii()
        && let Ok(latin) = text.chars().map(u8::try_from).collect::<std::result::Result<Vec<u8>, _>>()
        && std::str::from_utf8(&latin).is_err()
    {
        return Ok(latin);
    }
    Ok(text.as_bytes().to_vec())
}

pub(crate) fn decode(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| e.as_bytes().iter().map(|&b| b as char).collect())
}

/// Add the key to the bytes, counting 1 to 255 and round again. Zero never comes out.
pub(crate) fn shift(bytes: &mut [u8], key: &[u32]) {
    shift_by(bytes, key.iter().map(|k| (k % 255) as u8));
}

pub(crate) fn unshift(bytes: &mut [u8], key: &[u32]) {
    shift_by(bytes, key.iter().map(|k| 255 - (k % 255) as u8));
}

fn shift_by(bytes: &mut [u8], key: impl Iterator<Item = u8>) {
    let key: Vec<u8> = key.collect();
    // Repeating the key first gives short ones a run long enough for vector instructions.
    let key = key.repeat(1024usize.div_ceil(key.len()));
    for chunk in bytes.chunks_mut(key.len()) {
        for (byte, &k) in chunk.iter_mut().zip(&key) {
            let sum = u16::from(*byte) + u16::from(k);
            // At most 510, so one round is all there is to take off.
            let once = if sum > 255 { sum - 255 } else { sum };
            *byte = if once == 0 { 255 } else { once as u8 };
        }
    }
}

/// Cut the signatures off both ends. The flag says whether they were there.
pub(crate) fn unwrap_signed(bytes: &[u8], signatures: &[&str]) -> Option<Vec<u8>> {
    signatures.iter().find_map(|s| {
        let rest = bytes.strip_prefix(s.as_bytes())?.strip_prefix(b" ")?;
        rest.strip_suffix(s.as_bytes())?.strip_suffix(b" ").map(<[u8]>::to_vec)
    })
}

/// `signature text signature`
pub(crate) fn sign(text: &[u8], signature: &str) -> Vec<u8> {
    [signature.as_bytes(), b" ", text, b" ", signature.as_bytes()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_survives() {
        for text in ["plain", "café", "Ã©", "سلام", "👋🏽 hi", "日本", "ÿþ", " padded "] {
            assert_eq!(decode(encode(text).unwrap()), text);
        }
        assert_eq!(encode("café").unwrap(), b"caf\xe9");
        assert_eq!(encode("a\0"), Err(Error::NulInText));
    }

    #[test]
    fn shift_matches_the_formula() {
        for k in 0..600u32 {
            let mut bytes: Vec<u8> = (0..=255).collect();
            shift(&mut bytes, &[k]);
            for (c, &got) in bytes.iter().enumerate() {
                let index = (c as u32 + k) % 255;
                assert_eq!(u32::from(got), if index == 0 { 255 } else { index }, "{c} + {k}");
            }
            unshift(&mut bytes, &[k]);
            assert!(bytes.iter().skip(1).copied().eq(1..=255));
        }
    }
}
