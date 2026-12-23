//! The picture ciphers behind Imagnito.
//!
//! * [`scramble`] turns a picture into noise and back (Image Encryptor).
//! * [`steganos`] hides text inside a picture you supply (Steganos).
//! * [`picit`] turns text into a small picture (PicIt).
//!
//! Each writes exactly what the Python original wrote for the same input, and reads
//! what it wrote. `tests/golden.rs` holds them to that.

mod error;
mod key;
mod mt;
pub mod picit;
pub mod scramble;
pub mod steganos;
mod text;

pub use error::{Error, Result};
pub use key::Key;
