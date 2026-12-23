# Imagnito

Encrypt pictures, hide text inside them, or turn text into a picture. One fast desktop app, written in Rust.

It replaces three of my Python programs, [Image Encryptor](https://github.com/Usama1k99/Image-Encryptor),
[Steganos](https://github.com/Usama1k99/Steganos) and [PicIt](https://github.com/Usama1k99/PicIt).
The ciphers are the same to the last byte, so their pictures open here, and new ones open there.

![Imagnito encrypting a picture](docs/screenshot.png)

## Tools

| Tool | What it does | Opens pictures from the original |
| --- | --- | --- |
| Image Encryptor | Turns a picture into coloured noise that only the key turns back. | 6.0.0 and later |
| Steganos | Stores text in a picture without a visible change. | Yes |
| PicIt | Turns text into a small square picture. | 1.1.0 and later |

- **It tells you when a key looks wrong**, rather than handing you more noise.
- **It recognises pictures.** Open one, and it knows whether to encrypt, decrypt or read it.
- **Any language and emoji work.** The originals garbled everything outside Western European letters.
- **Transparency and photo rotation are kept** when hiding text.
- **Nothing is left behind.** Previews stay in memory, and keys are never written to disk.

See [PERFORMANCE.md](PERFORMANCE.md) for how it compares with the Python versions.

## Install

Download `Imagnito.exe` from [Releases](https://github.com/Usama1k99/Imagnito/releases). There's nothing to install.
It isn't signed, so Windows may ask before it runs the first time.

To build it yourself, you need [Rust](https://rustup.rs) 1.95 or newer:

```bash
git clone https://github.com/Usama1k99/Imagnito.git
cd Imagnito
cargo build --release
```

The app is `target/release/Imagnito`. `Imagnito <files>` opens with those files.

## Use

Open, drop or paste a picture, type a key or press **New key**, and press the button on the right.
Keep a copy of the key. Without it, nobody can open the picture.

Send the results as files. Chat apps and social networks often convert pictures to JPEG, which destroys what's inside.

| Shortcut | Does |
| --- | --- |
| Ctrl+Enter | Run |
| Ctrl+O, Ctrl+V | Open, paste a picture |
| Ctrl+S | Save the result |
| Ctrl+K | Go to the key |
| Ctrl+1, 2, 3 | Switch tool |

## How safe is it?

Safe from curious eyes, not from an expert. These are ciphers I designed to learn from, kept as they were so
that old pictures still open. The shuffle depends on only 32 bits drawn from the key, however long it is, and
nothing detects tampering. For real secrets, use an established tool.

## Opening old Steganos pictures

Steganos marks its pictures with a signature that was never published. The released app has it built in. A copy you
build yourself uses a public one instead: it opens its own pictures, and the released app opens them too, but it
can't open those from Steganos or from the released app.

If you have the signature, put it in `steganos-signature.txt` next to this file before building, with the signature
on the first line and the prefix on the second. Git ignores that file.

## Development

| Folder | What's in it |
| --- | --- |
| `crates/core` | The ciphers, without any dependencies |
| `crates/gui` | The app |
| `tools` | Scripts that run the Python originals, for test data and benchmarks |

`cargo test` checks the ciphers against hundreds of results from the original programs.

## License

[GPL v3](LICENSE), like the originals. The fonts are Atkinson Hyperlegible Next and Mono, under the
[SIL Open Font License](crates/gui/assets/fonts/OFL.txt).
