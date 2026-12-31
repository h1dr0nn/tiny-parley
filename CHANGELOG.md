# Changelog

Versions follow [Semantic Versioning](https://semver.org). Until 1.0, a new minor version can change how things work.

## 0.4.5 - 2026-12-31

- When a newer version is out, a button at the top right shows what is new and installs it
- Models being downloaded are shown there too, with the progress and a way to cancel
- A newer version is noticed within hours, also after the computer slept or was offline
- The left edge of the sidebar is no longer cut off in narrow windows

## 0.4.4 - 2026-12-31

- Summaries say what was concluded in full sentences instead of repeating what people said word for word
- Summaries of long recordings cover the whole recording more evenly and no longer say the same thing in two sections

## 0.4.3 - 2026-12-31

- Added files are ready much sooner: 2 hours and 43 minutes of sound take 4 minutes on an Apple M5
- Quiet sentences next to long pauses are no longer left out of the transcript
- Reading a recording again after it ends uses several processor cores
- Sentences are translated four at a time on computers, and the progress is shown

## 0.4.2 - 2026-12-31

- The foot of the sidebar opens a menu with appearance, text size, language, models, the recordings folder and help
- Menus can be used with the arrow keys as soon as they open
- The blue outline shows only while moving with the keyboard, no longer around whole windows

## 0.4.1 - 2026-12-31

- Files that are added together become one recording, in the order of the list, which can be changed

## 0.4.0 - 2026-12-31

- Add Recording turns existing audio and video files into a transcript with speakers, a translation and a summary, like something recorded in the app
- Reads M4A, MP3, WAV, AAC, FLAC, OGG, Opus, AIFF, CAF, MP4, MOV, MKV and WebM. Files can be dropped anywhere in the window, several at once

## 0.3.1 - 2026-12-31

- Short facts, such as the date and length of a recording, are parted by a thin line

## 0.3.0 - 2026-12-31

The first public version. Tiny Parley records conversations, marks who said what, translates them live and writes the summary, on your own device.

### Recording

- Meetings with a live transcript and a label for each speaker
- Bilingual conversations with live translation into English, Vietnamese or both
- Several sources at once: microphones, computer audio and, on Windows, single apps
- Sources and the translation language can change during a recording
- Several recordings at the same time
- A recording cut short by a crash is finished at the next start

### Afterwards

- A second pass over the recording for a more accurate transcript
- Written summaries, on the device with Gemma 4 or Qwen3.5, or with Claude, OpenAI, Gemini or a compatible server
- Editing, renaming and merging speakers, and a player with a waveform coloured by speaker
- Export to Word, Markdown, text, SRT and M4A

### App

- Windows, macOS and Android
- Models are downloaded on the first start, with resume and checksums
- Updates from within the app; on Android it opens the download page
- Light and dark, English and Vietnamese, adjustable text size

### Known limits

- Vietnamese and English are the only spoken languages
- One voice is sometimes split into two speakers; they can be merged by hand
- Names and slang can be misheard; adding them to Shared Vocabulary in Settings helps
- Android cannot record phone calls
