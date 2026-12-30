# Handoff

State on 2026-12-30, for whoever continues on another computer. Read this, then PLAN.md and DECISIONS.md.

## Branches

- `main`: the desktop app. Version 0.1.0, not tagged yet.
- `android`: the Android port. Work in progress: its last commit was made when the work was interrupted. It passes the type check; nothing on it was reviewed, and what was tried on the phone is not recorded. It branched before the last changes on `main` (see "New and not tried"), so expect conflicts in `src/New.tsx`, `src/Recording.tsx`, `src/Sidebar.tsx`, `src/ui.tsx`, `src/store.ts`, `src-tauri/src/commands.rs` and `scripts/fetch-resources.mjs`.

The repository uses SHA-256 object names. Fork cannot open it; use the git command line.

## Setting up

1. Rust 1.101 (rust-toolchain.toml), Node 24, pnpm, Visual Studio C++ build tools.
2. `pnpm install`, `pnpm resources`. For Android also `pnpm resources --android` on that branch, NDK 28.1.
3. `pnpm tauri dev`, or for repeated tests a build with test features:
   `cargo build --release -p engine -p tiny-parley --features engine/sim,tiny-parley/sim --bins`. This build loads the page from `pnpm dev`, so changes to `src` show at once.
4. Put the repository and `target` on an SSD. On the old computer both were on a failing hard disk: builds took minutes and it damaged files silently.

Tests: `pnpm exec tsc`, `pnpm test`, `cargo test --release -p engine --lib --features sim`.

In the running app: start it with `TINY_PARLEY_DATA=<folder>` (test builds only) and `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9334`, then `PORT=9334 node scripts/e2e/<name>.mjs`. Needs `playwright-core`, which is not a dependency. `flow.mjs` also needs `CLIPS`, a folder with `conv_mic.wav` and `conv_rem.wav` (16 kHz mono, two sides of a bilingual conversation, about 35 s), and `REC`, the recordings folder. It records, edits, exports and trashes a recording of its own. Use an empty data folder: it expects no other recordings at the end.

## New and not tried

Added at the end, compiled but never used in the running app:

- Changing the microphone or the computer audio, or turning one off, while recording (`Engine::set_source`, `Quick` in `src/Recording.tsx`).
- Choosing the language to translate to, before and during a recording (`Meeting::target`).
- Checking a model file before its first use, and refusing translations in another script. Background: a damaged Hy-MT3 file wrote endless Chinese characters. The old file on disk no longer matched its checksum.
- Moving to the trash waits up to 4 s for the player to let go of the audio, then says so in plain words.
- Most fixes from the first review: silent connections, cancelling, truncated answers, shutdown, journal recovery, concurrent documents.

Tried and fine: sidebar, window and menu animations; the menu, right click, F2 and rename of a recording in the sidebar.

## Next

1. Run everything under "New and not tried" in the app.
2. Measure word error rates again after the change to language detection: `eval asr <models> <list> <vi|en> 40`. Limit 11 %.
3. Kill the app while recording and see that the next start finishes the recording. Try the model download in the app.
4. Record a real bilingual video from the computer's audio again.
5. Second review by `agy` (at most 3 rounds). From round 1, one finding was rejected: reading a WAV while it is written. A torn read fails and is skipped until the next pass.
6. `pnpm tauri build` without the `sim` features, install it, run it.
7. Finish and review `android`, merge it, then CHANGELOG and tag `v0.1.0`.
8. macOS: `.github/workflows/build.yml` builds it; nobody has run it on a Mac.

## How the owner wants it

- Talk to the owner in Vietnamese, briefly. Code, commits and documents in English.
- Work on your own: decide, note it in DECISIONS.md, do not ask unless access is missing or something cannot be undone. Check reports yourself before believing them.
- Conventional Commits, only when it builds and passes. Push only when told. Versions stay 0.x until the owner publishes.
- The look follows macOS 27, polished, nothing generic. On Windows: Windows caption buttons and a menu button. Traffic lights only on macOS.
- Every control is our own (`src/ui.tsx`): no native select, confirm, colour input or tooltip. Things that open and close are animated. Text areas have a fixed height.
- English by default. Title Case for labels and buttons, sentence case for hints. No em dashes, no slogans. The README does not frame the app by platform or language.
- Speech recognition stays on TinyASR (github.com/dkaraush/tinyasr). Vietnamese and English first.
- In translation the original is larger than the translation. All models are in one settings tab, with readable names.
- Licence MIT, credit h1dr0n.
