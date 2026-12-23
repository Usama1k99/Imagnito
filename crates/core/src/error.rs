use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No key, or an empty list of numbers.
    EmptyKey,
    /// A number in a `[1, 2, 3]` key is negative or above 4294967295.
    KeyNumber,
    /// The text is empty.
    EmptyText,
    /// The text has a NUL character, which none of the formats can store.
    NulInText,
    /// The text needs more room than there is, both in bytes.
    TooLong { needed: usize, available: usize },
    /// The key doesn't open this picture.
    WrongKey,
    /// The picture needs a key and none was given.
    KeyNeeded,
    /// Nothing written by Steganos was found.
    NotSteganos,
    /// Nothing written by PicIt was found. With the wrong key it looks the same.
    NotPicIt,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::EmptyKey => f.write_str("Enter a key first."),
            Error::KeyNumber => f.write_str("Numbers in a [1, 2, 3] key must be from 0 to 4294967295."),
            Error::EmptyText => f.write_str("Enter some text first."),
            Error::NulInText => f.write_str("The text contains a NUL character, which can't be stored."),
            Error::TooLong { needed, available } => {
                write!(f, "The text needs {needed} bytes, but only {available} fit.")
            }
            Error::WrongKey => f.write_str("That key doesn't open this picture."),
            Error::KeyNeeded => f.write_str("This picture needs its key."),
            Error::NotSteganos => f.write_str("There's no hidden text in this picture."),
            Error::NotPicIt => f.write_str("Either the key is wrong, or this picture wasn't made from text."),
        }
    }
}

impl std::error::Error for Error {}
