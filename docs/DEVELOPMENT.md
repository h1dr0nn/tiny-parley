# Development

The repository uses SHA-256 object names. Some graphical Git clients cannot open it; the command line can.

## Setting up

Rust 1.101 (from `rust-toolchain.toml`), Node 24 and pnpm. Then:

| For | Also needed |
| --- | --- |
| Windows | Visual Studio C++ build tools |
| macOS | Xcode 26 or later, for the app icon |
| Android | JDK 17, Android SDK 37, NDK 28.1; `ANDROID_HOME`, `NDK_HOME` and `JAVA_HOME` set |

```
pnpm install
pnpm resources              # models and llama.cpp for this system, with checksums
pnpm resources --android    # and for Android
pnpm tauri dev
```

Release builds: `pnpm tauri build`, or `pnpm tauri android build --target aarch64 --apk`.

## Tests

```
pnpm typecheck
pnpm test
cargo test --release -p engine --lib --features sim
cargo test --release -p tiny-parley
```

The `sim` feature lets WAV files stand in for microphones. It must not be in a release build.

- **A whole recording without a window**: `cargo run --release -p engine --features sim --bin sim -- <models> <llama> <translation.gguf> <output> <meeting|translate> <mic.wav> [computer.wav]`, with absolute paths. `STEPS="8 0=other.wav; 16 1=off; 20 to=en"` changes sources and the language on the way, `IMPORT=1` adds the files, of any kind, as one recording instead of recording them, `CANCEL=2` gives that up after 2 seconds, `RESUME=1` finishes recordings that were cut off, `TRASH=1` removes the recording at the end.
- **Accuracy**: `cargo run --release -p engine --features sim --bin eval -- <mode> <models> ...`. Modes: `asr` for a list of labelled clips, `long` for whole recordings live and read again, `diar` for speakers, `summary` for a language model. The head of `crates/engine/src/bin/eval.rs` has the details.
- **The app on Windows**: build with `--features engine/sim,tiny-parley/sim`, start it with `TINY_PARLEY_DATA=<empty folder>` and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9334`, then run `PORT=9334 node scripts/e2e/<name>.mjs`. This needs `playwright-core`. `flow.mjs` also needs `CLIPS`, a folder with `conv_mic.wav` and `conv_rem.wav` (16 kHz mono, two sides of a conversation), and `REC`, the recordings folder.

## Releases

1. Set the version in `Cargo.toml` and `src-tauri/tauri.conf.json`, and describe it in `CHANGELOG.md` under `## <version> - <date>`.
2. Merge into `main`, then `git tag v<version> && git push origin v<version>`.

The tag starts `.github/workflows/release.yml`. It tests, builds Windows, macOS and Android, and puts the files into a draft release with notes from the changelog. Nothing is built without a tag. The draft is published by hand after the files were tried.

The Android app is signed with a key kept outside the repository, in the secrets `ANDROID_KEYSTORE` (base64) and `ANDROID_KEYSTORE_PASSWORD`. For a local build, `TINY_PARLEY_SIGNING` names a file with `storeFile`, `password` and `keyAlias`; without it the debug key signs.

## Conventions

- [Conventional Commits](https://www.conventionalcommits.org). Every commit builds and passes the tests.
- Decisions that are not obvious from the code go in [DECISIONS.md](DECISIONS.md).
- Controls come from `src/ui.tsx`, not from the browser. Things that open and close are animated.
- Facts on one line are parted by a thin vertical line (`Parts` in `src/ui.tsx`), never by a middle dot.
- Labels and buttons in title case, hints in sentence case. Every text exists in English and Vietnamese (`src/i18n.ts`).
