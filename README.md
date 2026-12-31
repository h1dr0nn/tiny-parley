# Tiny Parley

Records conversations, marks who said what, translates them live and writes the summary, on your own device.

- **Meeting**: a live transcript with each speaker marked. Afterwards an AI writes the minutes.
- **Translation**: the conversation as it is spoken, next to all of it in English, in Vietnamese or in both.
- Records several sources at once: microphones, everything the computer plays or, on Windows, single apps such as Zoom or a browser.
- Several recordings can run at the same time.
- Existing audio and video files can be added and go through the same steps.

Speech recognition, speaker separation and translation run on the device. Summaries can too, or they can use Claude, OpenAI, Gemini, Claude Code or any OpenAI-compatible server. With a cloud provider, the text of the transcript is sent to it; audio never is.

## What a recording leaves behind

One folder per recording, in `Documents/Tiny Parley` unless changed in Settings:

```
2026-12-30 20.46 Launch Plan/
  Minutes.docx
  Transcript.docx
  Audio.m4a
  data/session.json
```

File names follow the interface language. The app also exports Markdown, plain text and SRT.

## Status

- Windows 11: works. Windows 10 should, but has not been tried.
- macOS 14.6 or later on Apple silicon: works.
- Android: in testing.
- Spoken languages so far: Vietnamese and English. TinyASR has models for 75.

## Requirements

- For local summaries: 2.6 GB of disk space for Gemma 4 E2B, or 3 GB for Qwen3.5 4B and preferably a graphics card with 6 GB of memory
- For translation: 1.4 GB of disk space

## Building

Needs Rust 1.101, Node 24 and pnpm. [Development](docs/DEVELOPMENT.md) has the details for each system, and the tests.

```
pnpm install
pnpm resources        # downloads the models and llama.cpp, with checksums
pnpm tauri dev
pnpm tauri build
```

## Layout

| Folder | What is in it |
| --- | --- |
| `crates/tinyasr` | TinyASR, unmodified copy of [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) |
| `crates/engine` | Capture, recognition, speakers, translation, summaries, files |
| `src-tauri` | The app around it, on desktop and Android |
| `src` | The interface (React) |
| `docs` | Development and decisions |

## Licence

MIT, © 2026 h1dr0n. Third-party parts are listed in [LICENSES.md](LICENSES.md).
