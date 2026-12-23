# Imagnito

Image Encryptor, Steganos and PicIt in one egui desktop app. `crates/core` holds the ciphers, `crates/gui` the app.

## Rules

- The ciphers must keep giving exactly the results of the Python originals. `cargo test` checks that.
- Never change the original projects (Image Encryptor, Steganos, PicIt). They're only for reference.
- `steganos-signature.txt` is private. Never commit it, print it or paste it anywhere. A release build needs it in place.

## Releasing

1. Bump `version` in `Cargo.toml`, add the version to `CHANGELOG.md`, and refresh `docs/screenshot.png` if the look changed.
2. Run `cargo test --workspace`, `cargo clippy --workspace --all-targets` and `cargo fmt --check`.
3. Build with the local folders left out of the exe (Git Bash):

   ```bash
   RUSTFLAGS="--remap-path-prefix=$(cygpath -w ~/.cargo)=cargo --remap-path-prefix=$(cygpath -w "$PWD")=imagnito" \
     cargo build --release -p imagnito --target-dir target/dist
   ```

4. Try `target/dist/release/Imagnito.exe` itself, then commit, push, and publish it:
   `gh release create vX.Y.Z target/dist/release/Imagnito.exe --title "Imagnito X.Y.Z"`.
5. **After every release, replace `D:\Softwares\Imagnito\Imagnito.exe` with the released exe** and compare the checksums.
   If the app is open, don't close it, since work in it may be unsaved. Windows allows renaming a running exe: rename the old one, put
   the new one in place, and delete the old one once the app is closed.
