//! Image Encryptor: shuffle every colour value of the picture, then XOR with the key.
//!
//! Works in place on RGB bytes. The size of the picture never changes.

use crate::Key;
use crate::key::{SeedRule, seed};
use crate::mt;

/// The versions of Image Encryptor whose pictures can be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// After 6.0.0. New pictures use this.
    Current,
    /// 6.0.0, as published on GitHub.
    V6,
}

impl Version {
    fn seed(self, key: &Key) -> u32 {
        let rule = match self {
            Version::Current => SeedRule::Weighted,
            Version::V6 => SeedRule::Average,
        };
        seed(key.values().iter().rev().copied(), rule)
    }
}

pub fn encrypt(rgb: &mut [u8], key: &Key, version: Version) {
    let key = key.wrapped();
    mt::shuffle(rgb, version.seed(&key));
    xor(rgb, &key);
}

pub fn decrypt(rgb: &mut [u8], key: &Key, version: Version) {
    let key = key.wrapped();
    xor(rgb, &key);
    mt::unshuffle(rgb, version.seed(&key));
}

/// What [`decrypt_any`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decrypted {
    pub version: Version,
    /// The result still looks like noise, so the key is probably wrong.
    pub suspicious: bool,
}

/// Decrypt with whichever version gives a picture rather than noise.
///
/// Nothing in an encrypted picture says which version made it, or whether a key is right.
/// If neither gives a picture, the result is that of the current version.
pub fn decrypt_any(rgb: &mut [u8], width: usize, key: &Key) -> Decrypted {
    decrypt(rgb, key, Version::Current);
    if !looks_scrambled(rgb, width) {
        return Decrypted { version: Version::Current, suspicious: false };
    }
    encrypt(rgb, key, Version::Current);
    decrypt(rgb, key, Version::V6);
    if !looks_scrambled(rgb, width) {
        return Decrypted { version: Version::V6, suspicious: false };
    }
    encrypt(rgb, key, Version::V6);
    decrypt(rgb, key, Version::Current);
    Decrypted { version: Version::Current, suspicious: true }
}

/// Whether neighbouring pixels are no more alike than pixels far apart.
///
/// Any real picture, even a grainy one, is smoother than that.
pub fn looks_scrambled(rgb: &[u8], width: usize) -> bool {
    const SAMPLES: usize = 20_000;
    let pixels = rgb.len() / 3;
    if width < 2 || pixels < 64 {
        return false;
    }
    let step = (pixels / SAMPLES).max(1);
    let difference = |a: usize, b: usize| -> u64 {
        (0..3).map(|c| u64::from(rgb[a * 3 + c].abs_diff(rgb[b * 3 + c]))).sum()
    };
    let (mut near, mut far, mut count) = (0, 0, 0u64);
    for a in (0..pixels - 1).step_by(step).filter(|a| a % width != width - 1) {
        near += difference(a, a + 1);
        // A stride with no relation to the width, so it lands anywhere in the picture.
        far += difference(a, (a.wrapping_mul(2_654_435_761) + pixels / 3) % pixels);
        count += 1;
    }
    // Flat drawings have next to no contrast anywhere. Noise has plenty.
    far > count * 3 * 8 && near * 100 > far * 90
}

fn xor(rgb: &mut [u8], key: &Key) {
    let key: Vec<u8> = key.values().iter().map(|&k| reverse_bits(k)).collect();
    let key = key.repeat(4096usize.div_ceil(key.len()));
    for chunk in rgb.chunks_mut(key.len()) {
        for (byte, k) in chunk.iter_mut().zip(&key) {
            *byte ^= k;
        }
    }
}

/// The low byte of the number with its binary digits, at least eight of them, reversed.
fn reverse_bits(k: u32) -> u8 {
    let digits = (32 - k.leading_zeros()).max(8);
    (k.reverse_bits() >> (32 - digits)) as u8
}
