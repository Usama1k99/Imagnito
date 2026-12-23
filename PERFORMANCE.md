# Performance

Imagnito against the Python programs it replaces: the same ciphers, the same input, the same output.

| Operation | Python | Imagnito | Faster | Python memory | Imagnito memory |
| --- | ---: | ---: | ---: | ---: | ---: |
| **Image Encryptor** | | | | | |
| Encrypt a 2 MP picture | 249 ms | 15 ms | 17× | 152 MB | 17 MB |
| Decrypt a 2 MP picture | 650 ms | 24 ms | 27× | 215 MB | 18 MB |
| Encrypt a 12 MP picture | 1.97 s | 115 ms | 17× | 732 MB | 77 MB |
| Decrypt a 12 MP picture | 5.62 s | 164 ms | 34× | 1,105 MB | 80 MB |
| **Steganos** | | | | | |
| Hide 1,000 characters | 6.53 ms | 1.27 ms | 5× | 38 MB | 16 MB |
| Reveal 1,000 characters | 3.76 ms | 0.01 ms | 483× | 39 MB | 17 MB |
| Hide 100,000 characters | 572 ms | 1.95 ms | 294× | 41 MB | 17 MB |
| Reveal 100,000 characters | 333 ms | 0.61 ms | 549× | 42 MB | 17 MB |
| **PicIt** | | | | | |
| Create from 10,000 characters | 5.09 ms | 0.11 ms | 47× | 37 MB | 5 MB |
| Read 10,000 characters | 5.03 ms | 0.26 ms | 19× | 37 MB | 5 MB |
| Create from 1,000,000 characters | 515 ms | 6.43 ms | 80× | 77 MB | 9 MB |
| Read 1,000,000 characters | 556 ms | 21 ms | 27× | 84 MB | 11 MB |

The app itself is one file of 9 MB. The three originals take 106, 111 and 36 MB.

## How it was measured

- AMD Ryzen 5 7600X, 32 GB of memory, Windows 11 Pro, Rust 1.100.1, Python 3.13.3, NumPy 2.5.3, Pillow 12.0.0.
- Times are the median of 3 to 5 runs in Python and 15 to 25 in Rust. They cover the cipher, not opening or
  saving files or drawing the window.
- Memory is the peak of the whole process. For Python that includes the interpreter, NumPy and Pillow, about 35 MB.
- Imagnito's side is the engine the app uses, without its window. The open app takes about 75 MB, plus the
  pictures in it.
- Steganos works on a 2 MP picture. The input is kept, as in the app, so hiding includes copying that picture.
  For short texts, the copy is most of the time.
- Results vary by some percent from run to run, and very short times by more.

To repeat it, with the Python sources laid out as `tools/golden.py` describes:

```bash
cargo build --release -p imagnito-core --example bench
python tools/benchmark.py ORIGINALS
```

## Where it comes from

- **Shuffling in place.** The originals build a list with the new position of every byte, which takes 8 bytes for each
  byte of the picture. Imagnito swaps the bytes directly.
- **Unshuffling without sorting.** Python sorts that list to undo the shuffle. Imagnito replays the same swaps
  backwards. The random numbers only come forwards, so it keeps small checkpoints of the generator and produces them
  block by block.
- **Two threads.** One makes the random numbers while the other moves the bytes, and asks the processor for the
  memory it needs next ahead of time.
- **Plain integers.** The seed is a sum of the picture's bytes and the key's. It fits in ordinary integers, so there's
  no need for Python's unlimited ones.
- **Bits as bits.** Steganos and PicIt turned every character into text such as `"01000001"` and back. Imagnito
  works on the bits themselves.

## Still the same ciphers

None of this changes a result. The tests compare Imagnito with 488 results made by the original programs, over
different sizes, keys, texts and security levels, and all of them match byte for byte.
