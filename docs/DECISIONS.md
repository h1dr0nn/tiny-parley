# Decisions

**TinyASR for recognition.** Copied unmodified from commit `c2e03f2`. Small, fast on a CPU, with one Vietnamese model and one English/Russian/Ukrainian model. Word error rate on 40 FLEURS clips each, as recorded live with the language known: Vietnamese 6.8 %, English 7.1 %.

**Language is decided twice.** The detector hears the audio; the text is checked as well. English with a Vietnamese accent often sounds Vietnamese to the detector, and the Vietnamese model then writes poor English. When its text has almost no Vietnamese marks, the utterance starts again with the English model. Found with a real recording of a bilingual host.

**Speakers are decided twice.** Live labels come from a quick online method. When recording ends, speakrs with pyannote community-1 goes over the whole recording and corrects them. On a computer without an NVIDIA card this runs at 3 to 4 times real time, so an hour takes 15 to 20 minutes.

**One track per source.** A microphone and the computer's audio are recognised separately, so talking over each other loses nothing.

**Local models through llama-server.** A separate process on a random port with a random key. A crash in it cannot take the recording down. Vulkan covers all graphics cards. One summary model runs at a time. The translation model may run beside it: making a summary wait for another conversation to end would be worse, and llama.cpp moves layers to the processor when the graphics card is full.

**Audio is on disk at all times.** Tracks and a journal are written while recording. After a crash the next start finishes the recording.

**API keys are in the system's credential store**, never in the settings file.

**The interface is in English unless changed.** The language of summaries is separate and follows the conversation by default.

**Window frame follows the system.** Traffic lights and the system menu bar on macOS. Caption buttons on the right and a menu button on Windows. Both show the same commands, defined once in `src/AppMenu.tsx`.

**The interface is drawn with our own controls**, so both systems look the same and nothing falls back to browser widgets.

**Android asks only for what is recorded.** A source that is turned on during a recording goes through the same steps as at the start: permission, Android's question about recording other apps, then the type of the foreground service. When phone audio is turned off, or stopped from the status bar, screen sharing ends and the service gives that type up, because Android refuses to renew it.

**The Android package leaves out the Core ML models.** On a Mac they are in the same folder; `tauri.android.conf.json` names the files a phone can use.

**Deleting on Android is final.** The app's own files have no system trash, so the labels say delete.

**The first start has two pages.** What the app does, then the models to download. The page can be left while they arrive, and only its buttons close it. Someone who downloads the summary model there has it chosen as the provider. Phones are offered the same.

**The default microphone and the computer's audio are switches** when a recording is set up. They are always there; only sources that were added can be removed.

**The app icon is one Icon Composer document**, `design/AppIcon.icon`, with a light and a dark version. `scripts/icons.py` draws the other sizes from the same shapes.

**A translated conversation has three panes** on one surface, parted by thin lines. On the left what was said, by whom, each sentence in its own language. On the right all of it in English above all of it in Vietnamese, as plain text without names. The language button decides both what is translated and what is shown: Both, or one language in one pane. There is no second setting for it. Changing it also translates what was said before. Phones show the languages while recording and the conversation afterwards.

**Only scrolling up stops a recording from following the newest line.** Distance from the end does not: a long sentence arrives at once and is taller than any limit.

**Nobody is taken to be the user.** The loudest voice in the microphone used to be called "Me", which was a guess and often wrong with several people in a room. Everyone is a numbered speaker until named.

**A finished recording is read again.** Live recognition works on one utterance at a time and has to cut long speech. After a recording ends, each track goes through the recognizer once more in stretches of one language, with everything around each word there to hear. On real far-field recordings this brought back words lost at cuts and corrected product names. On clean read speech the difference is small. Sentences that stay the same keep their translation. If the second reading has far fewer words, the first is kept.

**Long speech is cut after a sentence.** Someone who talks for more than 16 seconds without a real pause used to be cut wherever the limit fell. Now the utterance ends at its last full stop and the rest starts the next one. A change of speaker also moves to the nearest sentence end or pause, because the speaker model is off by a word or two.

**Gemma 4 E2B is the first choice for summaries, also on phones.** Compared on the same real recording, with Vietnamese minutes: the 4-bit version trained for quantization (2.6 GB) covered every topic with times and corrected misheard product names. Its 2-bit version for phones (2.2 GB) wrote generalities and invented tasks. Qwen3.5 2B (1.3 GB) was readable but left out a topic and invented decisions. Qwen3.5 4B stays as the second choice on computers. On a phone the context is smaller, so long transcripts are summarized in parts.

**The app updates itself from GitHub Releases.** It asks for the newest published release at the start and every six hours, which can be turned off, and installs only when told. The clock decides when to ask, checked every five minutes and when the app comes to the front, because timers stand still while a computer sleeps. Without an answer it asks again after 15 minutes and keeps showing what it knew. A newer version puts a button at the right end of the toolbar, with the first four points of the notes; nothing opens by itself, since a recording may be running. The same button shows every download in progress, models too, and is gone when there is nothing to show. A download is used only if it matches the SHA-256 that GitHub lists for the file. On macOS the new app must also have the same identifier, the expected version and an intact signature; it is copied beside the old one, which stays until the copy is complete. On Windows the installer runs in its passive mode. Android installs only through the system, so the app opens the release page. Nothing is replaced while a recording or summary is unfinished. Tauri's updater was not used: it needs one more signing key and a file for each release, and the source would still be the same GitHub account.

**An added file goes the way of a recording.** Its sound is written as the same raw files, searched for which language is spoken when, then read once, labelled, translated and summarized by the same steps. A file that is cut off by quitting starts over at the next start. It can be cancelled, which deletes only what the app made. The recording carries the date of the file, less its length, because summaries turn "next Friday" into a date. Only one file or recording is processed at a time; the others wait.

**Files added together are parts of one recording.** Recorders split long recordings, and one meeting can have pauses. They are joined in the order of their names, numbers counted as numbers, with a second of silence between them so that no sentence runs across. The list can be reordered. Files that belong to different recordings are added one at a time.

**Files are decoded by Symphonia and ropus on every system.** Each system has decoders of its own, but they differ in what they read and would need three implementations. These two are plain Rust and gave the same transcript for 13 kinds of files. Symphonia does not decode Opus, which voice messages and WebM use, so ropus does. AMR and WMA are not read.

**A file is read once, in pieces, on several cores.** A live recording needs streaming recognition for the text on the screen; a file does not, and going through that made it many times slower. Now a light pass finds the languages, and only the accurate pass writes text. The sound is cut about every two minutes where it is quietest, and up to four pieces are read at a time, never more than half of the cores. The speakers are found meanwhile where a GPU does it, and four sentences are translated at once except on phones. While something is being recorded, new pieces run at low priority. On an M5, 354 seconds of English went from 51 to 9.3 seconds. Word errors on two test files did not grow: 6.9 to 6.7 % in English, 5.9 to 5.5 % in Vietnamese. A file of 2 h 43 min took 238 seconds and at most 2.1 GB of memory.

**Speech without words is read again on its own.** Next to long pauses and in quick exchanges the accurate pass passes over short sentences that it does understand when it hears them alone. After each piece, every stretch where the voice detector hears speech for 0.8 seconds and no word was written is read separately. A single word is dropped, since it is mostly the end of the one before. A long meeting with six people gained about 3 % more words, and a file of 2 h 43 min takes 256 instead of 238 seconds. On four test files read from a script, where little is passed over, word errors moved by 0.35 points at most, up in Vietnamese and down in English.

**A small model is shown how to write a point, and code tidies up after it.** Asked for detailed notes, Gemma E2B copied half sentences of speech into the summary. Now the instructions show one exchange and the point it becomes. A recording that does not fit is read in parts of about 25 minutes, each giving 5 to 10 points, because in longer parts the model picked a few lines from the start. Points said twice, times given as a range and a missing first heading are fixed by code, which is more reliable than one more rule. A meeting of 2 h 36 min takes about a minute and a half on an M5. A small model still lists some proposals as decisions.
