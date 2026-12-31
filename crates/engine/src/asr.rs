//! Live and offline speech recognition on top of TinyASR.
//!
//! TinyASR recognizes one language per session, so audio is first cut into utterances by voice activity. Each
//! utterance gets its language (fixed by the user or identified), its own streaming session for live text, and is
//! closed at a pause. If the whole utterance turns out to be in the other language it is recognized again.

use crate::{SR, work::{cores, in_order}};
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};
use tinyasr::{Event, Models, Options, Session, Transcription, Vad, VadState};

const CHUNK: usize = 512;
const VAD_ON: f32 = 0.5;
const VAD_OFF: f32 = 0.35;
/// Audio kept from before speech was detected, so first consonants survive.
const PREROLL: usize = SR * 3 / 10;
/// Pause that ends an utterance once the recognizer hears a finished sentence.
const END_SILENCE: usize = SR * 5 / 10;
/// Pause that ends it whatever was said.
const LONG_SILENCE: usize = SR * 13 / 10;
/// After this much audio a short pause is enough. If it is not the end of a sentence, the utterance ends at the last
/// one there was, and what follows starts the next utterance.
const SOFT_MAX: usize = SR * 16;
const SOFT_SILENCE: usize = SR * 3 / 10;
const HARD_MAX: usize = SR * 28;
/// Speech needed before the language is guessed for live text.
const LID_AFTER: usize = SR * 12 / 10;
/// Confidence needed to leave the language of the previous utterance.
const LID_SWITCH: f32 = 0.65;

/// Speech this long without a word was passed over.
const MISSED: usize = SR * 8 / 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Vi,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Vi => "vi",
            Lang::En => "en",
        }
    }
    pub fn other(self) -> Lang {
        match self {
            Lang::Vi => Lang::En,
            Lang::En => Lang::Vi,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Lang::Vi => "Vietnamese",
            Lang::En => "English",
        }
    }
}

/// `None` means identify per utterance.
pub type LangChoice = Option<Lang>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

pub struct AsrModels {
    vi: Models,
    en: Models,
    lid: tinyasr::lid::Model,
    vad: Vad,
}

impl AsrModels {
    pub fn load(dir: &Path) -> Result<Self> {
        let vad_path = dir.join("silero_vad.onnx");
        let vad_bytes = std::fs::read(&vad_path)?;
        let load = |f: &str| Models::load_file(dir.join(f), &vad_path).map_err(|e| anyhow!("{f}: {e}"));
        let mut lid = tinyasr::lid::Model::from_file(dir.join("tinylid.bin")).map_err(|e| anyhow!("tinylid: {e}"))?;
        lid.set_vad(&vad_bytes).map_err(|e| anyhow!("{e}"))?;
        Ok(Self {
            vi: load("vi.tzf")?,
            en: load("en-ru-uk.tzf")?,
            lid,
            vad: Vad::from_onnx(&vad_bytes).map_err(|e| anyhow!("{e}"))?,
        })
    }

    pub fn models(&self, lang: Lang) -> &Models {
        match lang {
            Lang::Vi => &self.vi,
            Lang::En => &self.en,
        }
    }

    pub fn detect(&self, audio: &[f32]) -> Option<(Lang, f32)> {
        let (code, p) = self.lid.detect(audio, &["vi", "en"])?;
        Some((if code == "vi" { Lang::Vi } else { Lang::En }, p))
    }

    /// Full-context recognition of finished audio.
    pub fn transcribe(&self, audio: &[f32], lang: Lang, terms: &[String]) -> Vec<Word> {
        let Ok(mut t) = Transcription::new(self.models(lang), lang.code(), tinyasr::DEFAULT_BEAM) else {
            return vec![];
        };
        let phrases: Vec<&str> = terms.iter().map(String::as_str).collect();
        t.set_context_phrases(&phrases, 0.0);
        t.push(audio);
        t.finish();
        let mut out = vec![];
        push_words(&mut out, t.flatten(), 0.0);
        out
    }
}

/// A stretch of a recording in one language, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub start: f32,
    pub end: f32,
    pub lang: Lang,
}

/// The stretches of a recording, from what was heard live: (start, end, language) of each utterance in order.
pub fn stretches(heard: &[(f32, f32, Lang)], end: f32) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = vec![];
    let mut before = 0.0;
    for &(start, stop, lang) in heard {
        match out.last_mut() {
            Some(s) if s.lang == lang => {}
            Some(s) => {
                s.end = ((before + start) / 2.0).max(s.start);
                let start = s.end;
                out.push(Stretch { start, end, lang });
            }
            None => out.push(Stretch { start: 0.0, end, lang }),
        }
        before = stop.max(before);
    }
    out
}

/// Cuts sound into pieces of about two minutes where it is quietest.
fn pieces(audio: &[f32]) -> Vec<(usize, usize)> {
    const PIECE: usize = 120 * SR;
    const AROUND: usize = 10 * SR;
    const STEP: usize = SR / 10;
    let loud = |i: usize| audio[i..i + 3 * STEP].iter().map(|x| x * x).sum::<f32>();
    let mut out = vec![];
    let mut from = 0;
    while audio.len() - from > PIECE + PIECE / 2 {
        let near = (from + PIECE - AROUND..from + PIECE + AROUND).step_by(STEP);
        let at = near.min_by(|&a, &b| loud(a).total_cmp(&loud(b))).unwrap() + 3 * STEP / 2;
        out.push((from, at));
        from = at;
    }
    out.push((from, audio.len()));
    out
}

impl AsrModels {
    /// Which language is spoken when, in a file nobody has heard yet. Only listens for that, which is quick; `reread`
    /// then writes it down. None when `stop` says so.
    pub fn languages(&self, audio: &[f32], stop: &(dyn Fn() -> bool + Sync), progress: &dyn Fn(f32)) -> Option<Vec<Stretch>> {
        let piece = |&(from, to): &(usize, usize), done: &AtomicUsize| {
            let mut vad = VadState::new();
            let mut last = None;
            let mut found = vec![];
            let (mut start, mut silence) = (None, 0);
            for (i, c) in audio[from..to].chunks_exact(CHUNK).enumerate() {
                if i % 100 == 0 && stop() {
                    return None;
                }
                let at = from + i * CHUNK;
                let p = self.vad.chunk(&mut vad, c);
                silence = if p >= VAD_OFF { 0 } else { silence + CHUNK };
                if p >= VAD_ON && start.is_none() {
                    start = Some(at.saturating_sub(PREROLL).max(from));
                }
                if let Some(s) = start
                    && (silence >= END_SILENCE || at - s > SOFT_MAX || at + 2 * CHUNK > to)
                {
                    let l = pick(last, self.detect(&audio[s..at + CHUNK]));
                    last = Some(l);
                    found.push((s as f32 / SR as f32, (at + CHUNK - silence) as f32 / SR as f32, l));
                    start = None;
                }
                done.fetch_add(CHUNK, Ordering::Relaxed);
            }
            Some(found)
        };
        let mut heard = vec![];
        let whole = in_order(&pieces(audio), cores(), piece, |done, new| {
            progress(done as f32 / audio.len().max(1) as f32);
            heard.extend(new.into_iter().flatten());
        });
        whole.then(|| stretches(&heard, audio.len() as f32 / SR as f32))
    }

    /// Where somebody speaks in this sound, which starts at `from`, and `found` has no words. Next to long pauses the
    /// recognizer passes over quiet sentences that it does understand on their own.
    fn missed(&self, audio: &[f32], from: usize, found: &[(Lang, Vec<Word>)]) -> Vec<(usize, usize)> {
        let to = from + audio.len();
        let mut free = vec![];
        let mut last = from;
        for w in found.iter().flat_map(|f| &f.1) {
            let (a, b) = ((w.start * SR as f32) as usize, (w.end * SR as f32) as usize);
            if a > last + MISSED {
                free.push((last, a));
            }
            last = last.max(b);
        }
        if to > last + MISSED {
            free.push((last, to));
        }
        if free.is_empty() {
            return free;
        }
        let mut vad = VadState::new();
        let mut speech: Vec<(usize, usize)> = vec![];
        for (i, c) in audio.chunks_exact(CHUNK).enumerate() {
            let at = from + i * CHUNK;
            if self.vad.chunk(&mut vad, c) >= VAD_ON {
                match speech.last_mut() {
                    Some(s) if at - s.1 < END_SILENCE => s.1 = at + CHUNK,
                    _ => speech.push((at, at + CHUNK)),
                }
            }
        }
        let inside = |&(a, b): &(usize, usize)| {
            speech.iter().map(move |s| (s.0.max(a), s.1.min(b))).filter(|s| s.1 >= s.0 + MISSED).map(move |s| (s.0.saturating_sub(PREROLL).max(a), (s.1 + PREROLL).min(b)))
        };
        free.iter().flat_map(inside).collect()
    }

    /// Reads a finished recording again. With all of the sound there the words come out better than they did live, and
    /// nothing is lost where live utterances were cut. `guessed`: nobody said which language it was in.
    /// `got` is told how much is done, 0 to 1, and what is finished so far. None when `stop` says so.
    pub fn reread(
        &self,
        audio: &[f32],
        mut parts: Vec<Stretch>,
        guessed: bool,
        terms: &[String],
        stop: &(dyn Fn() -> bool + Sync),
        got: &mut dyn FnMut(f32, &[(Lang, Vec<Word>)]),
    ) -> Option<Vec<(Lang, Vec<Word>)>> {
        let cut = |s: &Stretch| {
            let at = |t: f32| ((t * SR as f32) as usize).min(audio.len());
            &audio[at(s.start)..at(s.end)]
        };
        if guessed && parts.len() > 1 {
            // a few unclear words are easily taken for the other language
            for i in 0..parts.len() {
                let s = parts[i];
                if s.end - s.start < 6.0 && !self.detect(cut(&s)).is_some_and(|(l, p)| l == s.lang && p > 0.8) {
                    parts[i].lang = parts[if i > 0 { i - 1 } else { 1 }].lang;
                }
            }
            parts = stretches(&parts.iter().map(|s| (s.start, s.end, s.lang)).collect::<Vec<_>>(), parts.last()?.end);
        }
        let phrases: Vec<&str> = terms.iter().map(String::as_str).collect();
        // (which part it belongs to, language, from, to)
        let work: Vec<(usize, Lang, usize, usize)> = (parts.iter().enumerate())
            .flat_map(|(i, s)| {
                let from = ((s.start * SR as f32) as usize).min(audio.len());
                pieces(cut(s)).into_iter().map(move |(a, b)| (i, s.lang, from + a, from + b))
            })
            .collect();
        let read = |&(part, lang, from, to): &(usize, Lang, usize, usize), done: &AtomicUsize| {
            let mut found: Vec<(Lang, Vec<Word>)> = vec![];
            let mut take = |piece: Vec<tinyasr::Word>| {
                let mut w = vec![];
                push_words(&mut w, piece, from as f32 / SR as f32);
                if guessed && lang == Lang::Vi && written(&join_words(&w)) == Some(Lang::En) {
                    let near = |t: f32| ((t * SR as f32) as usize).clamp(from, to);
                    let (a, b) = (near(w[0].start - 0.2), near(w.last().unwrap().end + 0.2));
                    let mut en = self.transcribe(&audio[a..b], Lang::En, terms);
                    if !en.is_empty() {
                        en.iter_mut().for_each(|w| (w.start, w.end) = (w.start + a as f32 / SR as f32, w.end + a as f32 / SR as f32));
                        return found.push((Lang::En, en));
                    }
                }
                found.push((lang, w));
            };
            let Ok(mut t) = Transcription::new(self.models(lang), lang.code(), tinyasr::DEFAULT_BEAM) else { return Some((part, found)) };
            t.set_context_phrases(&phrases, 0.0);
            // in portions: the recognizer lets go of what it has read
            for c in audio[from..to].chunks(SR * 20) {
                if stop() {
                    return None;
                }
                t.push(c);
                t.by_ref().for_each(&mut take);
                done.fetch_add(c.len(), Ordering::Relaxed);
            }
            t.finish();
            t.by_ref().for_each(&mut take);
            for (start, end) in self.missed(&audio[from..to], from, &found) {
                if stop() {
                    return None;
                }
                let mut w = self.transcribe(&audio[start..end], lang, terms);
                w.iter_mut().for_each(|w| (w.start, w.end) = (w.start + start as f32 / SR as f32, w.end + start as f32 / SR as f32));
                // a single word is mostly the end of the one before
                if w.len() > 1 {
                    let at = found.partition_point(|(_, f)| f.first().is_none_or(|f| f.start < w[0].start));
                    found.insert(at, (lang, w));
                }
            }
            Some((part, found))
        };
        let mut out: Vec<(Lang, Vec<Word>)> = vec![];
        let mut last = usize::MAX;
        let whole = in_order(&work, cores(), read, |done, new| {
            for (part, found) in new {
                for (lang, w) in found {
                    let Some(b) = w.first() else { continue };
                    let ends = match out.last() {
                        Some((l, open)) if part == last && *l == lang => {
                            let a = open.last().unwrap();
                            let (pause, long) = (b.start - a.end, w.last().unwrap().end - open[0].start);
                            let ended = a.text.ends_with(['.', '?', '!']);
                            ended && (pause > 0.5 || long > 16.0) || pause > 1.3 || long > 40.0
                        }
                        _ => true,
                    };
                    if ends {
                        out.push((lang, vec![]));
                    }
                    out.last_mut().unwrap().1.extend(w);
                    last = part;
                }
            }
            // the last one may go on
            got(done as f32 / audio.len().max(1) as f32, &out[..out.len().saturating_sub(1)]);
        });
        if !whole {
            return None;
        }
        Some(out)
    }
}

fn push_words(out: &mut Vec<Word>, words: impl IntoIterator<Item = tinyasr::Word>, offset: f32) {
    for w in words {
        match out.last_mut() {
            Some(last) if w.join => {
                last.text.push_str(&w.text);
                last.end = offset + w.end;
            }
            _ => out.push(Word { text: w.text, start: offset + w.start, end: offset + w.end }),
        }
    }
}

pub fn join_words(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(w.text.trim());
    }
    s
}

pub struct Utterance {
    pub start: f32,
    pub end: f32,
    pub lang: Lang,
    pub words: Vec<Word>,
    /// 16 kHz audio of the utterance, for the speaker model.
    pub audio: Vec<f32>,
}

pub enum AsrEvent {
    Partial { start: f32, lang: Lang, text: String },
    Final(Utterance),
    /// Speech that produced no words: the live line must be cleared.
    Dropped,
}

struct Open<'m> {
    start: usize,
    audio: Vec<f32>,
    fed: usize,
    speech: usize,
    silence: usize,
    /// The recognizer judged the current pause to be the end of a sentence.
    ended: bool,
    session: Option<(Lang, Session<'m>)>,
    committed: Vec<Word>,
    shown: String,
}

/// Recognizer of one audio track. Feed it 16 kHz mono in any chunk size.
pub struct LiveTrack<'m> {
    m: &'m AsrModels,
    choice: LangChoice,
    /// Language of the previous utterance.
    last: Option<Lang>,
    terms: Vec<String>,
    vad: VadState,
    pending: Vec<f32>,
    preroll: Vec<f32>,
    pos: usize,
    open: Option<Open<'m>>,
    clock: Instant,
    /// Fewer live corrections, for slow machines.
    pub low_cpu: bool,
}

impl<'m> LiveTrack<'m> {
    pub fn new(m: &'m AsrModels, choice: LangChoice, terms: Vec<String>) -> Self {
        Self {
            m,
            choice,
            last: choice,
            terms,
            vad: VadState::new(),
            pending: vec![],
            preroll: vec![],
            pos: 0,
            open: None,
            clock: Instant::now(),
            low_cpu: false,
        }
    }

    pub fn push(&mut self, x: &[f32], out: &mut Vec<AsrEvent>) {
        self.pending.extend_from_slice(x);
        let whole = self.pending.len() / CHUNK * CHUNK;
        let ready: Vec<f32> = self.pending.drain(..whole).collect();
        for c in ready.chunks_exact(CHUNK) {
            self.chunk(c, out);
        }
    }

    pub fn finish(&mut self, out: &mut Vec<AsrEvent>) {
        let mut tail = std::mem::take(&mut self.pending);
        tail.resize(CHUNK, 0.0);
        self.chunk(&tail, out);
        if let Some(o) = self.open.take() {
            self.close(o, false, out);
        }
    }

    fn chunk(&mut self, c: &[f32], out: &mut Vec<AsrEvent>) {
        let p = self.m.vad.chunk(&mut self.vad, c);
        self.pos += CHUNK;
        let Some(o) = self.open.as_mut() else {
            self.preroll.extend_from_slice(c);
            if p >= VAD_ON {
                let audio = std::mem::take(&mut self.preroll);
                self.open = Some(Open {
                    start: self.pos - audio.len(),
                    audio,
                    fed: 0,
                    speech: CHUNK,
                    silence: 0,
                    ended: false,
                    session: None,
                    committed: vec![],
                    shown: String::new(),
                });
            } else if self.preroll.len() > PREROLL {
                let cut = self.preroll.len() - PREROLL;
                self.preroll.drain(..cut);
            }
            return;
        };
        o.audio.extend_from_slice(c);
        if p >= VAD_OFF {
            o.speech += CHUNK;
            o.silence = 0;
            o.ended = false;
        } else {
            o.silence += CHUNK;
        }
        let n = o.audio.len();
        let ended = o.silence >= LONG_SILENCE || o.ended && o.silence >= if n > SOFT_MAX { SOFT_SILENCE } else { END_SILENCE };
        let long = n > HARD_MAX || n > SOFT_MAX && o.silence >= SOFT_SILENCE && [". ", "? ", "! "].iter().any(|e| o.shown.contains(e));
        if ended || long {
            let o = self.open.take().unwrap();
            self.close(o, !ended, out);
            return;
        }
        if o.session.is_none() {
            let lang = match self.choice {
                Some(l) => Some(l),
                None if o.speech >= LID_AFTER => Some(pick(self.last, self.m.detect(&o.audio))),
                None => None,
            };
            if let Some(l) = lang {
                o.session = session(self.m, l, &self.terms, self.clock, self.low_cpu).map(|s| (l, s));
            }
        }
        // the recognizer works in blocks of a few hundred ms; feeding it every 32 ms only adds overhead
        if o.session.is_some() && n - o.fed >= CHUNK * 4 {
            feed(o, out);
            let wrong = o.session.as_ref().is_some_and(|(l, _)| *l == Lang::Vi) && written(&o.shown) == Some(Lang::En);
            if self.choice.is_none() && wrong {
                // start the utterance over with the English model; what is on screen stays until it catches up
                o.session = session(self.m, Lang::En, &self.terms, self.clock, self.low_cpu).map(|s| (Lang::En, s));
                o.committed.clear();
                o.fed = 0;
                feed(o, out);
            }
        }
    }

    /// `talking`: the speaker has not finished, so the last sentence is left for the next utterance.
    fn close(&mut self, mut o: Open<'m>, talking: bool, out: &mut Vec<AsrEvent>) {
        let offset = o.start as f32 / SR as f32;
        let had_text = !o.shown.is_empty();
        let read = written(&o.shown);
        let mut lang = self.choice.or(read).unwrap_or_else(|| pick(self.last, self.m.detect(&o.audio)));
        let mut words = match o.session.take() {
            Some((l, mut s)) if l == lang => {
                for e in s.push(&o.audio[o.fed..]).into_iter().chain(s.finish()) {
                    match e {
                        Event::Commit(w) => push_words(&mut o.committed, w, 0.0),
                        Event::Replace(w) => {
                            o.committed.clear();
                            push_words(&mut o.committed, w, 0.0);
                        }
                        _ => {}
                    }
                }
                std::mem::take(&mut o.committed)
            }
            _ => self.m.transcribe(&o.audio, lang, &self.terms),
        };
        if self.choice.is_none() && lang == Lang::Vi && written(&join_words(&words)) == Some(Lang::En) {
            lang = Lang::En;
            words = self.m.transcribe(&o.audio, lang, &self.terms);
        }
        if words.is_empty() {
            if had_text {
                out.push(AsrEvent::Dropped);
            }
            return;
        }
        self.last = Some(lang);
        if talking && let Some(k) = last_end(&words) {
            // right after the last word: the start of the next one is only roughly known
            let end = words[k - 1].end + ((words[k].start - words[k - 1].end) / 2.0).clamp(0.0, 0.1);
            let at = ((end * SR as f32) as usize).min(o.audio.len());
            words.truncate(k);
            let audio = o.audio.split_off(at);
            self.open = Some(Open {
                start: o.start + at,
                fed: 0,
                speech: audio.len().saturating_sub(o.silence),
                audio,
                silence: o.silence,
                ended: false,
                session: None,
                committed: vec![],
                shown: String::new(),
            });
        }
        let words: Vec<Word> =
            words.into_iter().map(|w| Word { start: w.start + offset, end: w.end + offset, ..w }).collect();
        out.push(AsrEvent::Final(Utterance {
            start: words[0].start,
            end: words.last().unwrap().end,
            lang,
            words,
            audio: o.audio,
        }));
    }
}

/// Where to end an utterance that has to end while someone is talking: the number of words before the last sentence,
/// or before the longest pause when it is all one sentence.
fn last_end(words: &[Word]) -> Option<usize> {
    let inner = 1..words.len();
    let gap = |k: &usize| words[*k].start - words[k - 1].end;
    let sentence = |k: &usize| words[k - 1].text.ends_with(['.', '?', '!']) && words[k - 1].end > 2.0;
    inner.clone().rev().find(sentence).or_else(|| {
        let half = words.last()?.end / 2.0;
        inner.filter(|k| words[*k].start > half).max_by(|a, b| gap(a).total_cmp(&gap(b)))
    })
}

fn session<'m>(m: &'m AsrModels, l: Lang, terms: &[String], clock: Instant, low_cpu: bool) -> Option<Session<'m>> {
    let opt = Options { clock: Some(Box::new(move || clock.elapsed().as_secs_f64())), low_cpu, ..Default::default() };
    let mut s = Session::new(m.models(l), l.code(), opt).ok()?;
    let phrases: Vec<&str> = terms.iter().map(String::as_str).collect();
    s.set_context_phrases(&phrases, 0.0);
    Some(s)
}

fn pick(last: Option<Lang>, found: Option<(Lang, f32)>) -> Lang {
    match (last, found) {
        (Some(last), Some((l, p))) if l != last && p < LID_SWITCH => last,
        (_, Some((l, _))) => l,
        (last, None) => last.unwrap_or(Lang::Vi),
    }
}

/// The language of the text itself, when there is enough of it to tell. English with a Vietnamese accent sounds
/// Vietnamese to the detector, and the Vietnamese model then writes English, only less well than the English one.
pub fn written(text: &str) -> Option<Lang> {
    let marked = |w: &&str| w.chars().any(|c| !c.is_ascii() && c.is_alphabetic());
    let words: Vec<&str> = text.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).collect();
    let share = words.iter().filter(|w| marked(w)).count() as f32 / words.len().max(1) as f32;
    // in ordinary Vietnamese about two words in three carry a mark
    match words.len() {
        n if n >= 5 && share < 0.1 => Some(Lang::En),
        n if n >= 3 && share > 0.4 => Some(Lang::Vi),
        _ => None,
    }
}

fn feed(o: &mut Open, out: &mut Vec<AsrEvent>) {
    let Some((lang, s)) = o.session.as_mut() else { return };
    let events = s.push(&o.audio[o.fed..]);
    o.fed = o.audio.len();
    let mut live = None;
    for e in events {
        match e {
            Event::Commit(w) => {
                push_words(&mut o.committed, w, 0.0);
                live.get_or_insert_with(Vec::new);
            }
            Event::Partial { open, tail } => {
                let mut w = vec![];
                push_words(&mut w, open.into_iter().chain(tail), 0.0);
                live = Some(w);
            }
            Event::Eou { p, .. } => o.ended = p > 0.5 && o.silence > 0,
            _ => {}
        }
    }
    if let Some(w) = live {
        let text = [join_words(&o.committed), join_words(&w)].join(" ").trim().to_string();
        if !text.is_empty() && text != o.shown {
            o.shown = text.clone();
            out.push(AsrEvent::Partial { start: o.start as f32 / SR as f32, lang: *lang, text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_tells_its_language() {
        assert_eq!(written("It is one of the days that I work as an MC"), Some(Lang::En));
        assert_eq!(written("I met Nguyễn yesterday at the big office in town again and again"), Some(Lang::En));
        assert_eq!(written("Đây là một trong những điểm du lịch"), Some(Lang::Vi));
        assert_eq!(written("Team mình deploy bản mới lên server rồi nhé"), Some(Lang::Vi));
        assert_eq!(written("OK anh"), None);
    }

    #[test]
    fn a_recording_is_read_language_by_language() {
        let s = |start, end, lang| Stretch { start, end, lang };
        let heard = [(1.0, 3.0, Lang::Vi), (3.5, 6.0, Lang::Vi), (8.0, 9.0, Lang::En), (9.5, 11.0, Lang::Vi)];
        assert_eq!(stretches(&heard, 12.0), [s(0.0, 7.0, Lang::Vi), s(7.0, 9.25, Lang::En), s(9.25, 12.0, Lang::Vi)]);
        assert_eq!(stretches(&[], 12.0), []);
    }

    #[test]
    fn long_speech_ends_after_a_sentence() {
        let w = |t: &str, start: f32| Word { text: t.into(), start, end: start + 0.4 };
        let two = [w("Xong", 0.0), w("rồi.", 2.0), w("Còn", 2.5), w("một", 3.0), w("việc.", 3.5)];
        assert_eq!(last_end(&two), Some(2));
        let one = [w("khoảng", 0.0), w("một", 0.5), w("trăm", 1.0), w("nghìn", 1.9), w("đồng", 2.4)];
        assert_eq!(last_end(&one), Some(3));
        assert_eq!(last_end(&one[..1]), None);
    }

    #[test]
    fn the_first_utterance_is_not_biased() {
        assert_eq!(pick(None, Some((Lang::En, 0.55))), Lang::En);
        assert_eq!(pick(Some(Lang::Vi), Some((Lang::En, 0.55))), Lang::Vi);
        assert_eq!(pick(None, None), Lang::Vi);
    }
}
