# Tiny Parley

A Windows and macOS app that records meetings and bilingual conversations in Vietnamese and English.

- **Meeting**: live transcript with each speaker marked. Afterwards an AI writes the minutes.
- **Translation**: every sentence is translated as it is spoken, Vietnamese to English and back.
- Records several sources at once: microphones, everything the computer plays, or single apps such as Zoom or a browser.
- Several recordings can run at the same time.

Speech recognition, speaker separation and translation run on the computer. Summaries can too, or they can use Claude, OpenAI, Gemini, Claude Code or any OpenAI-compatible server. With a cloud provider, the text of the transcript is sent to it; audio never is.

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

## Requirements

- Windows 10 or 11 (64-bit), or macOS 14.6 on Apple silicon
- For local summaries: 3 GB of disk space, and preferably a graphics card with 6 GB of memory
- For translation: 1.2 GB of disk space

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
