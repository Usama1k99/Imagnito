# Changelog

## 1.1.0

- When an operation finishes, a small note above the main button says so for two seconds.
- The line under every result shows how long the operation took.

## 1.0.0

The first version. It brings Image Encryptor, Steganos and PicIt together in one app, rewritten in Rust.

### The same

- All three ciphers give exactly the results of the Python versions.
- Pictures from Image Encryptor 6.0.0, Steganos and PicIt 1.1.0, and anything later, can be opened.

### Better

- Pictures are encrypted 17 times faster and decrypted up to 34 times faster, with about a tenth of the memory.
  Steganos and PicIt are 5 to 549 times faster. See `PERFORMANCE.md`.
- The window stays responsive while it works, can be resized, and takes dropped and pasted pictures.
- A warning when a decrypted picture still looks scrambled.
- A live count of how much text fits in a picture.
- Undo after clearing or replacing something, and a question before closing with unsaved work.
- Every key has its own five colours, so a mistyped one stands out without showing it.
- One button is blue at a time: the next step.
- A larger view with zoom, instead of temporary files opened in another program.
- Keys are 24 letters and digits that are hard to mix up, instead of a list of numbers.

### Fixed

- Text outside Western European letters, such as Hindi, Arabic, Japanese or emoji, was garbled without warning.
- File names with more than one dot lost all but the last.
- Photos taken sideways opened on their side.
- Hiding text removed transparency.
- Saved files are written completely before they replace an existing one.
