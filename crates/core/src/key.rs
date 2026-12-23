//! Keys, and the seeds drawn from them.

use crate::{Error, Result};

/// A key as the originals read it: a JSON list of whole numbers if it is one,
/// or else the code of each character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    values: Vec<u32>,
    typed: bool,
}

impl Key {
    pub fn parse(text: &str) -> Result<Key> {
        let (values, typed) = match number_list(text) {
            Some(list) => (list.ok_or(Error::KeyNumber)?, false),
            None => (text.chars().map(u32::from).collect(), true),
        };
        if values.is_empty() { Err(Error::EmptyKey) } else { Ok(Key { values, typed }) }
    }

    pub(crate) fn values(&self) -> &[u32] {
        &self.values
    }

    /// Image Encryptor and PicIt wrap typed characters, but not listed numbers, to a byte.
    pub(crate) fn wrapped(&self) -> Key {
        let wrap = |&v: &u32| if self.typed { v % 256 } else { v };
        Key { values: self.values.iter().map(wrap).collect(), typed: self.typed }
    }

    /// `1,2,3`, the way Steganos stores a key inside a picture.
    pub(crate) fn listed(&self) -> String {
        self.values.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
    }
}

/// `None` if this isn't a list of whole numbers, `Some(None)` if one is out of range.
fn number_list(text: &str) -> Option<Option<Vec<u32>>> {
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r');
    let inner = text.trim_matches(space).strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim_matches(space).is_empty() {
        return Some(Some(Vec::new()));
    }
    let mut values = Some(Vec::new());
    for item in inner.split(',') {
        let item = item.trim_matches(space);
        let digits = item.strip_prefix('-').unwrap_or(item);
        let valid = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        if !valid || (digits.len() > 1 && digits.starts_with('0')) {
            return None;
        }
        let number = if digits == "0" { Some(0) } else { item.parse().ok() };
        values = values.zip(number).map(|(mut list, n)| {
            list.push(n);
            list
        });
    }
    Some(values)
}

/// How a program turns the folded key into a seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeedRule {
    /// Add the average: PicIt, and Image Encryptor 6.0.0.
    Average,
    /// Add `sum * length + sum`: Image Encryptor after 6.0.0.
    Weighted,
}

/// The originals fold the key with integers that grow without limit, then keep 32 bits.
/// Every step needs only those bits, except the divisions, whose result is fixed once the
/// running value passes the next key value. So: the low bits, and a value that saturates.
pub(crate) fn seed(values: impl ExactSizeIterator<Item = u32> + Clone, rule: SeedRule) -> u32 {
    let len = values.len() as u64;
    let sum: u64 = values.clone().map(u64::from).sum();
    let mut values = values.map(u64::from);
    let first = values.next().unwrap_or(0);
    let (mut low, mut full) = (first as u32, first);
    for b in values {
        let b_low = b as u32;
        (low, full) = match (low % 2 == 0, b % 2 == 0) {
            (true, true) => {
                (low.wrapping_mul(2).wrapping_add(b_low), full.saturating_mul(2).saturating_add(b))
            }
            (true, false) => (b_low.wrapping_mul(2).wrapping_add(low), full.saturating_add(2 * b)),
            (false, true) => {
                let quotient = 1 + b / full;
                (quotient as u32, quotient)
            }
            (false, false) => {
                let quotient = b.abs_diff(full) / full;
                (
                    low.wrapping_mul(b_low).wrapping_add(quotient as u32),
                    full.saturating_mul(b).saturating_add(quotient),
                )
            }
        };
    }
    low.wrapping_add(match rule {
        SeedRule::Average => (sum / len.max(1)) as u32,
        SeedRule::Weighted => (sum as u32).wrapping_mul(len as u32).wrapping_add(sum as u32),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lists_and_text() {
        let values = |s: &str| Key::parse(s).map(|k| k.values);
        assert_eq!(values(" [1, 20,300]\n"), Ok(vec![1, 20, 300]));
        assert_eq!(values("[-0]"), Ok(vec![0]));
        assert_eq!(values("ab"), Ok(vec![97, 98]));
        for text in ["[1, 2.0]", "[01]", "[1,]", "[true]", "[\"a\"]", "[1 2]", "[[1]]", "12"] {
            assert_eq!(values(text), Ok(text.chars().map(u32::from).collect()), "{text}");
        }
        assert_eq!(values(""), Err(Error::EmptyKey));
        assert_eq!(values("[ ]"), Err(Error::EmptyKey));
        assert_eq!(values("[-1]"), Err(Error::KeyNumber));
        assert_eq!(values("[4294967296]"), Err(Error::KeyNumber));
    }

    #[test]
    fn wraps_only_typed_characters() {
        assert_eq!(Key::parse("Ā").unwrap().wrapped().values, [0]);
        assert_eq!(Key::parse("[256]").unwrap().wrapped().values, [256]);
    }
}
