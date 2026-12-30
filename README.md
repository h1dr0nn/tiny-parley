# Tiny Parley

Records conversations, marks who said what, translates them live and writes the summary, on your own device.

- **Meeting**: a live transcript with each speaker marked. Afterwards an AI writes the minutes.
- **Translation**: every sentence appears with its translation as it is spoken.
- Records several sources at once: microphones, everything the computer plays, or single apps such as Zoom or a browser.
- Several recordings can run at the same time.

Speech recognition, speaker separation and translation run on the device. Summaries can too, or they can use Claude, OpenAI, Gemini, Claude Code or any OpenAI-compatible server. With a cloud provider, the text of the transcript is sent to it; audio never is.

## What a recording leaves behind

One folder per recording, in `Documents/Tiny Parley` unless changed in Settings:

```
2026-12-30 20.46 Kế hoạch ra mắt/
  Minutes.docx
  Transcript.docx
  Audio.m4a
  data/session.json
```

File names follow the interface language. The app also exports Markdown, plain text and SRT.

## Status

- Windows 11: works. Windows 10 should, but has not been tried.
- macOS 14.6 on Apple silicon: written, not tested yet.
- Android: in progress.
- Spoken languages so far: Vietnamese and English. TinyASR has models for 75.

## Requirements

- For local summaries: 3 GB of disk space, and preferably a graphics card with 6 GB of memory
- For translation: 1.4 GB of disk space

## Building

Needs Rust 1.101, Node 24, pnpm and, on Windows, the Visual Studio C++ build tools.

```
pnpm install
pnpm resources        # downloads the models and llama.cpp, with checksums
pnpm tauri dev
pnpm tauri build
```

Tests: `cargo test -p engine --lib`, `cargo test -p tiny-parley`, `pnpm test`.

The `sim` feature lets WAV files stand in for microphones. It is for testing and must not be in a release build.

## Layout

| Folder | What is in it |
| --- | --- |
| `crates/tinyasr` | TinyASR, unmodified copy of [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) |
| `crates/engine` | Capture, recognition, speakers, translation, summaries, files |
| `src-tauri` | The desktop shell |
| `src` | The interface (React) |
| `docs` | Plan and decisions |

## Licence

MIT, © 2026 h1dr0n. Third-party parts are listed in [LICENSES.md](LICENSES.md).
