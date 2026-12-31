//! One recording from start to finished documents.
//!
//! ```text
//! capture threads → mixer thread → recognizer thread per track → labeller thread → translator thread
//!                        ↓                                            ↑
//!                    WAV files  →  full diarization thread (GPU only) ┘
//! ```
//! Several recordings can run at once; each has its own threads and shares the loaded models.

use crate::{
    SR,
    asr::{AsrEvent, AsrModels, Lang, LangChoice, LiveTrack, Stretch, Utterance, stretches},
    audio::{
        self, CaptureEvent, HI, Source,
        archive::{Wav, peaks, read_wav, to_m4a},
        import::Reader,
        mixer::{Decimator, Mixer},
    },
    diar::{Diarizer, FAST, OnlineSpeakers, Turn, rename, split},
    download, export, llama,
    llm::{LOCAL_CONTEXT, Llm, Provider},
    store::{Journal, Kind, Meeting, Segment, Speaker, Status, Store, translate_to},
    summary,
    translate::{self, Translator},
    work::in_order,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded, unbounded};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use speakrs::ExecutionMode;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The speakers of a file, being looked for.
type Turns = Option<JoinHandle<Result<Vec<Turn>>>>;

#[derive(Clone, Debug, Deserialize)]
pub struct Start {
    pub kind: Kind,
    pub title: String,
    pub lang: LangChoice,
    pub sources: Vec<Source>,
    /// None: whatever is said is translated to the other language.
    #[serde(default)]
    pub target: LangChoice,
    #[serde(default)]
    pub terms: Vec<String>,
}

/// What was recorded with something else.
#[derive(Clone, Debug, Deserialize)]
pub struct Import {
    /// Several are parts of one recording, in this order.
    pub paths: Vec<PathBuf>,
    pub kind: Kind,
    pub title: String,
    pub lang: LangChoice,
    #[serde(default)]
    pub target: LangChoice,
    #[serde(default)]
    pub terms: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    /// Loudness per track and recorded time, about 12 times a second.
    Level { levels: Vec<f32>, elapsed: f32, paused: bool },
    /// Words still changing; empty text clears the line.
    Partial { track: usize, start: f32, lang: Lang, text: String },
    PartialTranslation { track: usize, text: String },
    Segment { segment: Segment },
    Translation { id: u32, text: String },
    /// Speakers of segments already shown were corrected.
    Speakers { speakers: Vec<Speaker>, changed: Vec<(u32, Option<String>)> },
    Lost { track: usize, reason: String },
    Restored { track: usize },
    /// Something does not work, but recording goes on.
    Problem { reason: String },
    /// The recording ended; these are the steps after it: "text", "speakers", "translation", "audio",
    /// "documents". "waiting": another one is in them. A file that was added has "read" and "listen" before them.
    /// `done`: how much of the step, 0 to 1, when that is known.
    Progress { step: &'static str, done: Option<f32> },
    /// A file was not wanted after all; there is no such recording any more.
    Gone,
    /// Finished: read the recording again.
    Ready,
    Failed { reason: String },
    /// The summary is being written: all of its text so far.
    Writing { text: String },
    /// The summary is done (read the recording again), or was not made and why.
    Summary { problem: Option<String> },
}

impl Event {
    fn step(step: &'static str) -> Self {
        Event::Progress { step, done: None }
    }
}

pub type Emit = Arc<dyn Fn(&str, Event) + Send + Sync>;

#[derive(Clone)]
pub struct Paths {
    /// Speech and speaker models.
    pub models: PathBuf,
    pub llama: PathBuf,
    /// The downloaded translation model.
    pub translation_model: ModelFile,
    /// The downloaded models for summaries, by the name in `Llm::model`.
    pub summary_models: Vec<(&'static str, ModelFile)>,
}

#[derive(Clone)]
pub struct ModelFile {
    pub path: PathBuf,
    /// Empty: not checked (test tools).
    pub sha256: String,
}

/// How to write a summary.
#[derive(Clone, Debug, Deserialize)]
pub struct Ask {
    /// Empty for the usual one of the recording's kind.
    #[serde(default)]
    pub template: String,
    /// None: the main language of the recording.
    pub lang: Option<Lang>,
    #[serde(default)]
    pub extra: String,
}

pub struct Engine {
    pub store: Store,
    paths: Paths,
    asr: Mutex<Option<Arc<AsrModels>>>,
    translator: Mutex<Weak<Translator>>,
    emit: Emit,
    /// Language of default names and documents.
    pub ui: Mutex<Lang>,
    live: Mutex<Vec<Arc<Live>>>,
    /// Finishing uses a lot of memory: one recording at a time.
    finishing: Mutex<()>,
    local: Mutex<()>,
    /// Summaries being written, with their cancel flags.
    writing: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Documents are written by several threads.
    documents: Mutex<()>,
    /// Model files found intact since the app started.
    checked: Mutex<HashSet<PathBuf>>,
    /// The app is about to exit: unfinished work stays for the next start.
    closing: AtomicBool,
    /// Added files that are not wanted any more while they are being worked on.
    dropped: Mutex<HashSet<String>>,
}

struct Live {
    id: String,
    stop: AtomicBool,
    paused: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// The capture of every source; None for one that is turned off.
    taps: Mutex<Vec<Option<Tap>>>,
    tx: Sender<CaptureEvent>,
}

struct Tap {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Tap {
    fn open(track: usize, source: Source, tx: Sender<CaptureEvent>) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = audio::start(track, source, tx, stop.clone())?;
        Ok(Self { stop, thread })
    }

    fn close(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

impl Live {
    fn close_taps(&self) {
        let taps: Vec<Tap> = self.taps.lock().drain(..).flatten().collect();
        // all at once: each takes a moment to notice
        taps.iter().for_each(|t| t.stop.store(true, Ordering::Relaxed));
        taps.into_iter().for_each(Tap::close);
    }

    /// Every source ended by itself, which only happens when something is broken.
    fn deaf(&self) -> bool {
        // held while a source is being changed, which can take a while
        let Some(taps) = self.taps.try_lock() else { return false };
        taps.iter().any(Option::is_some) && taps.iter().flatten().all(|t| t.thread.is_finished())
    }
}

impl Engine {
    pub fn new(root: &Path, paths: Paths, ui: Lang, emit: Emit) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store: Store::open(root)?,
            paths,
            asr: Mutex::default(),
            translator: Mutex::default(),
            emit,
            ui: Mutex::new(ui),
            live: Mutex::default(),
            finishing: Mutex::default(),
            local: Mutex::default(),
            writing: Mutex::default(),
            documents: Mutex::default(),
            checked: Mutex::default(),
            closing: AtomicBool::new(false),
            dropped: Mutex::default(),
        }))
    }

    pub fn can_translate(&self) -> bool {
        self.paths.translation_model.path.is_file()
    }

    pub fn active(&self) -> Vec<String> {
        self.live.lock().iter().map(|l| l.id.clone()).collect()
    }

    fn asr(&self) -> Result<Arc<AsrModels>> {
        let mut a = self.asr.lock();
        if a.is_none() {
            *a = Some(Arc::new(AsrModels::load(&self.paths.models)?));
        }
        Ok(a.clone().unwrap())
    }

    /// Loads the speech models ahead of the first recording.
    pub fn warm_up(self: &Arc<Self>) {
        let e = self.clone();
        std::thread::spawn(move || {
            if let Err(err) = e.asr() {
                log::error!("speech models: {err:#}");
            }
        });
    }

    /// Checks a model the first time it is used. It has to be read from disk then anyway.
    fn intact(&self, m: &ModelFile, cancel: &AtomicBool) -> Result<()> {
        if !m.sha256.is_empty() && !self.checked.lock().contains(&m.path) {
            download::check(&m.path, &m.sha256, cancel)?;
            self.checked.lock().insert(m.path.clone());
        }
        Ok(())
    }

    fn translator(&self) -> Result<Arc<Translator>> {
        let mut t = self.translator.lock();
        if let Some(t) = t.upgrade() {
            return Ok(t);
        }
        self.intact(&self.paths.translation_model, &self.closing)?;
        let new = Arc::new(Translator::start(&self.paths.llama, &self.paths.translation_model.path)?);
        *t = Arc::downgrade(&new);
        Ok(new)
    }

    pub fn start(self: &Arc<Self>, s: Start) -> Result<Meeting> {
        if s.sources.is_empty() {
            bail!("no audio source selected");
        }
        if s.kind == Kind::Translate && !self.can_translate() {
            bail!("the translation model is not downloaded");
        }
        let asr = self.asr().context("speech models")?;
        let usual = match (s.kind, *self.ui.lock()) {
            (Kind::Meeting, Lang::Vi) => "Cuộc họp",
            (Kind::Translate, Lang::Vi) => "Hội thoại song ngữ",
            (Kind::Meeting, Lang::En) => "Meeting",
            (Kind::Translate, Lang::En) => "Bilingual conversation",
        };
        let m = new_meeting(&s, usual, Status::Recording, chrono::Local::now().timestamp_millis());

        // open the devices first: nothing is created when one of them fails
        let (tx, rx) = unbounded();
        let mut taps = vec![];
        for (i, src) in s.sources.iter().enumerate() {
            match Tap::open(i, src.clone(), tx.clone()) {
                Ok(t) => taps.push(Some(t)),
                Err(e) => {
                    taps.into_iter().flatten().for_each(Tap::close);
                    return Err(e);
                }
            }
        }
        let live = Arc::new(Live {
            id: m.id.clone(),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            thread: Mutex::default(),
            taps: Mutex::new(taps),
            tx,
        });
        let dir = match self.store.create(m.clone()) {
            Ok(d) => d,
            Err(e) => {
                live.close_taps();
                return Err(e);
            }
        };
        self.live.lock().push(live.clone());
        let (e, l, meeting) = (self.clone(), live.clone(), m.clone());
        let spawned = std::thread::Builder::new().name("recording".into()).spawn(move || {
            let awake = crate::awake::Awake::hold();
            let r = e.record(&l, &meeting, &dir, asr, rx);
            l.stop.store(true, Ordering::Relaxed);
            l.close_taps();
            e.live.lock().retain(|x| x.id != l.id);
            if let Err(err) = r {
                log::error!("recording: {err:#}");
            }
            e.finish(&l.id);
            drop(awake);
        });
        match spawned {
            Ok(t) => *live.thread.lock() = Some(t),
            Err(e) => {
                live.close_taps();
                self.live.lock().retain(|x| x.id != live.id);
                return Err(e.into());
            }
        }
        Ok(m)
    }

    /// Adds files as if they had been one recording. Returns once it is known that they can be read; the rest happens in
    /// the background, one recording after another.
    pub fn import(self: &Arc<Self>, i: Import) -> Result<Meeting> {
        if i.kind == Kind::Translate && !self.can_translate() {
            bail!("the translation model is not downloaded");
        }
        let mut lengths = vec![];
        for p in &i.paths {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            lengths.push(length(p).map_err(|e| anyhow!("in {name}: {e:#}"))?);
        }
        let mut more = i.paths;
        if more.is_empty() {
            bail!("no file selected");
        }
        let path = more.remove(0);
        // files get this date when their recording ends
        let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let now = chrono::Utc::now();
        let ended = written.map_or(now, chrono::DateTime::<chrono::Utc>::from).min(now);
        let started = ended.timestamp_millis() - (lengths[0].unwrap_or(0.0) * 1000.0) as i64;
        let name = path.file_stem().map(|n| n.to_string_lossy().trim().to_string()).unwrap_or_default();
        let source = Source::Import { path, more };
        let s = Start { kind: i.kind, title: i.title, lang: i.lang, sources: vec![source], target: i.target, terms: i.terms };
        let m = new_meeting(&s, &name, Status::Processing, started);
        self.store.create(m.clone())?;
        let (e, id) = (self.clone(), m.id.clone());
        let (holding, held) = bounded(1);
        std::thread::Builder::new().name("import".into()).spawn(move || {
            let _awake = crate::awake::Awake::hold();
            let _ = holding.send(());
            e.finish(&id);
        })?;
        // Android would not let the app start working once it is off the screen
        let _ = held.recv();
        Ok(m)
    }

    /// Stops working on a file that was added and forgets it. The file itself stays where it is.
    pub fn cancel_import(&self, id: &str) -> Result<()> {
        let unfinished = |m: &Meeting| m.status != Status::Ready && !imported(m).is_empty();
        if self.store.read(id, unfinished) != Some(true) {
            bail!("the recording is finished");
        }
        self.dropped.lock().insert(id.into());
        Ok(())
    }

    fn is_dropped(&self, id: &str) -> bool {
        self.dropped.lock().contains(id)
    }

    /// Fails when nothing more should be done for this recording.
    fn go_on(&self, id: &str) -> Result<()> {
        if self.closing.load(Ordering::Relaxed) {
            bail!("the app is closing");
        }
        if self.is_dropped(id) {
            bail!("cancelled");
        }
        Ok(())
    }

    pub fn stop(&self, id: &str) {
        if let Some(l) = self.live.lock().iter().find(|l| l.id == id) {
            l.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn pause(&self, id: &str, paused: bool) {
        if let Some(l) = self.live.lock().iter().find(|l| l.id == id) {
            l.paused.store(paused, Ordering::Relaxed);
        }
    }

    /// Changes where a track of a running recording listens, or turns it off with None. A microphone stays a
    /// microphone: the tracks are told apart by it.
    pub fn set_source(&self, id: &str, track: usize, source: Option<Source>) -> Result<()> {
        let live = self.live.lock().iter().find(|l| l.id == id).cloned().context("the recording has ended")?;
        let was = self.store.read(id, |m| m.sources.get(track).cloned()).flatten().context("no such source")?;
        if source.as_ref().is_some_and(|s| s.is_mic() != was.is_mic()) {
            bail!("a microphone and computer audio cannot be swapped");
        }
        let mut taps = live.taps.lock();
        if live.stop.load(Ordering::Relaxed) || taps.len() <= track {
            bail!("the recording has ended");
        }
        let old = taps[track].take();
        let on = old.is_some();
        old.into_iter().for_each(Tap::close);
        if let Some(s) = &source {
            match Tap::open(track, s.clone(), live.tx.clone()) {
                Ok(t) => taps[track] = Some(t),
                Err(e) => {
                    if on {
                        taps[track] = Tap::open(track, was, live.tx.clone()).ok();
                    }
                    return Err(e);
                }
            }
        }
        drop(taps);
        self.store.update(id, |m| {
            m.off.retain(|t| *t != track);
            match source {
                Some(s) => m.sources[track] = s,
                None => m.off.push(track),
            }
        })?;
        // a warning about the old one no longer applies
        (self.emit)(id, Event::Restored { track });
        Ok(())
    }

    /// Sentences from now on are translated to `target`.
    pub fn set_target(&self, id: &str, target: LangChoice) -> Result<()> {
        self.store.update(id, |m| m.target = target).map(drop)
    }

    /// Stops everything and waits until the audio is safe on disk. For app exit; documents are made at next start.
    pub fn shut_down(&self) {
        self.closing.store(true, Ordering::Relaxed);
        for cancel in self.writing.lock().values() {
            cancel.store(true, Ordering::Relaxed);
        }
        let live: Vec<_> = self.live.lock().clone();
        for l in &live {
            l.stop.store(true, Ordering::Relaxed);
        }
        let began = Instant::now();
        while !self.live.lock().is_empty() && began.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(50));
        }
        // only Windows ends them with this process
        llama::stop_all();
    }

    fn record(
        self: &Arc<Self>,
        live: &Live,
        m: &Meeting,
        dir: &Path,
        asr: Arc<AsrModels>,
        rx: Receiver<CaptureEvent>,
    ) -> Result<()> {
        let _first = crate::work::Recording::begin();
        let id = m.id.as_str();
        let emit = |e: Event| (self.emit)(id, e);
        let tracks = m.sources.len();
        let mics: Vec<bool> = m.sources.iter().map(Source::is_mic).collect();
        let mut mix = Wav::create(&dir.join("data/mix.wav"), HI)?;
        let mut raw =
            (0..tracks).map(|i| Wav::create(&dir.join(format!("data/{i}.wav")), SR)).collect::<Result<Vec<_>>>()?;
        let next_id = AtomicU32::new(1);
        let elapsed = AtomicU32::new(0);
        let (utt_tx, utt_rx) = unbounded::<Heard>();
        let (tr_tx, tr_rx) = unbounded::<Job>();
        let done = AtomicBool::new(false);

        std::thread::scope(|sc| -> Result<()> {
            let mut to_asr = vec![];
            let mut recognizers = vec![];
            for track in 0..tracks {
                let (tx, rx) = unbounded::<Vec<f32>>();
                to_asr.push(tx);
                let (asr, utt_tx, tr_tx, terms) = (&asr, utt_tx.clone(), tr_tx.clone(), m.terms.clone());
                let (emit, translate) = (&emit, m.kind == Kind::Translate);
                recognizers.push(sc.spawn(move || {
                    let mut t = LiveTrack::new(asr, m.lang, terms);
                    let mut out = vec![];
                    let mut open = true;
                    while open {
                        match rx.recv() {
                            Ok(x) => {
                                // a slow machine falls behind: spend less on live text until it has caught up
                                t.low_cpu = rx.len() > 30;
                                t.push(&x, &mut out);
                                while let Ok(x) = rx.try_recv() {
                                    t.push(&x, &mut out);
                                }
                            }
                            Err(_) => {
                                t.finish(&mut out);
                                open = false;
                            }
                        }
                        for e in out.drain(..) {
                            match e {
                                AsrEvent::Partial { start, lang, text } => {
                                    if translate {
                                        let _ = tr_tx.send(Job::Partial { track, lang, text: text.clone() });
                                    }
                                    emit(Event::Partial { track, start, lang, text });
                                }
                                AsrEvent::Dropped => {
                                    let _ = tr_tx.send(Job::Clear { track });
                                    emit(Event::Partial { track, start: 0.0, lang: Lang::Vi, text: String::new() });
                                }
                                AsrEvent::Final(u) => {
                                    let _ = utt_tx.send(Heard::Utterance(track, u));
                                }
                            }
                        }
                    }
                }));
            }

            if m.kind == Kind::Translate {
                let emit = &emit;
                sc.spawn(move || self.translate_live(id, tr_rx, emit));
            } else {
                drop(tr_rx);
            }

            // labels
            {
                let (emit, next_id, done) = (&emit, &next_id, &done);
                let elapsed = &elapsed;
                let speakers = self.paths.models.join("speakrs");
                let back = utt_tx.clone();
                let translate = m.kind == Kind::Translate;
                sc.spawn(move || {
                    let (fast_tx, fast_rx) = bounded(1);
                    // full passes while recording
                    let full = sc.spawn({
                        let speakers = speakers.clone();
                        move || {
                            let mut d = Diarizer::open(&speakers).inspect_err(|e| log::error!("{e:#}")).ok();
                            let fast = d.as_ref().is_some_and(|d| d.fast);
                            let _ = fast_tx.send(fast);
                            if !fast {
                                return;
                            }
                            let mut wait = Duration::from_secs(20);
                            let mut last = Instant::now();
                            let mut seen = 0.0;
                            while !done.load(Ordering::Relaxed) {
                                std::thread::sleep(Duration::from_millis(200));
                                let now = f32::from_bits(elapsed.load(Ordering::Relaxed));
                                if last.elapsed() < wait || now - seen < 10.0 {
                                    continue;
                                }
                                let began = Instant::now();
                                for track in 0..tracks {
                                    let Ok(a) = read_wav(&dir.join(format!("data/{track}.wav"))) else { continue };
                                    let until = a.len() as f32 / SR as f32;
                                    match d.as_mut().unwrap().run(&a) {
                                        Ok(turns) => {
                                            let _ = back.send(Heard::Full { track, turns, until });
                                        }
                                        Err(e) => log::warn!("live diarization: {e:#}"),
                                    }
                                }
                                seen = now;
                                last = Instant::now();
                                // at most a tenth of the time, however long the recording gets
                                wait = Duration::from_secs(20).max(began.elapsed() * 10);
                            }
                        }
                    });
                    let fast = fast_rx.recv().unwrap_or(false);
                    let mut on: Vec<Option<OnlineSpeakers>> =
                        (0..tracks).map(|_| OnlineSpeakers::open(&speakers, fast).ok()).collect();
                    let mut journal = Journal::open(dir).ok();
                    let key = |t: usize, s: usize| format!("{t}-{s}");
                    let mut write = |s: &Segment| {
                        if let Some(Err(e)) = journal.as_mut().map(|j| j.add(s)) {
                            log::error!("journal: {e:#}");
                        }
                    };
                    for h in utt_rx {
                        match h {
                            Heard::Utterance(track, u) => {
                                let id_ = next_id.fetch_add(1, Ordering::Relaxed);
                                let who = on[track].as_mut().and_then(|o| o.assign(id_, u.start, u.end, &u.audio));
                                let s = Segment::from_words(id_, track, u.lang, who.map(|w| key(track, w)), u.words);
                                write(&s);
                                let mut new_speaker = None;
                                self.store.update_live(id, |m| {
                                    if let Some(k) = &s.speaker
                                        && !m.speakers.iter().any(|x| x.key == *k)
                                    {
                                        m.speakers.push(Speaker { key: k.clone(), name: None });
                                        new_speaker = Some(m.speakers.clone());
                                    }
                                    let at = m.segments.partition_point(|x| x.start <= s.start);
                                    m.segments.insert(at, s.clone());
                                });
                                if let Some(speakers) = new_speaker {
                                    emit(Event::Speakers { speakers, changed: vec![] });
                                }
                                emit(Event::Segment { segment: s.clone() });
                                if translate {
                                    let _ = tr_tx.send(Job::Final { track, id: s.id, lang: s.lang, text: s.text });
                                }
                            }
                            Heard::Full { track, turns, until } => {
                                let Some(o) = on[track].as_mut() else { continue };
                                let changed: Vec<(u32, Option<String>)> = o
                                    .correct(&turns, until)
                                    .into_iter()
                                    .map(|(i, s)| (i, s.map(|s| key(track, s))))
                                    .collect();
                                if changed.is_empty() {
                                    continue;
                                }
                                let mut speakers = vec![];
                                self.store.update_live(id, |m| {
                                    for s in &mut m.segments {
                                        if let Some((_, k)) = changed.iter().find(|c| c.0 == s.id) {
                                            s.speaker = k.clone();
                                            write(s);
                                        }
                                    }
                                    m.tidy_speakers();
                                    speakers = m.speakers.clone();
                                });
                                emit(Event::Speakers { speakers, changed });
                            }
                            Heard::End => break,
                        }
                    }
                    drop(tr_tx);
                    done.store(true, Ordering::Relaxed);
                    let _ = full.join();
                });
            }

            // the mixer runs on this thread
            let mut mixer = Mixer::new(&mics);
            let mut down: Vec<Decimator> = (0..tracks).map(|_| Decimator::default()).collect();
            let mut told = Instant::now();
            let mut asr_buf: Vec<Vec<f32>> = vec![vec![]; tracks];
            let result = loop {
                let stopping = live.stop.load(Ordering::Relaxed);
                mixer.set_paused(live.paused.load(Ordering::Relaxed));
                let mut events = vec![];
                match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(e) => events.push(e),
                    Err(_) if !live.stop.load(Ordering::Relaxed) && live.deaf() => break Err(anyhow!("all audio sources closed")),
                    Err(_) => {}
                }
                events.extend(rx.try_iter());
                for e in events {
                    match e {
                        CaptureEvent::Audio(p) => mixer.push(p.track, &p.samples, p.at),
                        CaptureEvent::Lost { track, reason } => emit(Event::Lost { track, reason }),
                        CaptureEvent::Restored { track } => emit(Event::Restored { track }),
                    }
                }
                let mut failed = None;
                mixer.pull(stopping, |f| {
                    let sum: Vec<f32> =
                        (0..f[0].len()).map(|i| soft(f.iter().map(|t| t[i]).sum::<f32>())).collect();
                    let mut r = mix.write(&sum);
                    for (i, t) in f.iter().enumerate() {
                        let x = down[i].run(t);
                        r = r.and_then(|_| raw[i].write(&x));
                        asr_buf[i].extend(x);
                    }
                    if let Err(e) = r {
                        failed.get_or_insert(e);
                    }
                });
                for (b, tx) in asr_buf.iter_mut().zip(&to_asr) {
                    if b.len() >= SR / 20 || (stopping && !b.is_empty()) {
                        let _ = tx.send(std::mem::take(b));
                    }
                }
                elapsed.store(mixer.elapsed().to_bits(), Ordering::Relaxed);
                if told.elapsed() >= Duration::from_millis(80) {
                    told = Instant::now();
                    emit(Event::Level {
                        levels: mixer.levels(),
                        elapsed: mixer.elapsed(),
                        paused: live.paused.load(Ordering::Relaxed),
                    });
                }
                if let Some(e) = failed {
                    break Err(e.context("the recording could not be written to disk"));
                }
                if stopping {
                    break Ok(());
                }
            };
            let secs = mixer.elapsed();
            let closed = raw.into_iter().fold(mix.finish(), |r, w| r.and(w.finish()));
            let result = result.and(closed);
            let saved = self.store.update(id, |m| {
                m.duration = secs;
                m.status = Status::Processing;
                if let Err(e) = &result {
                    m.problem = Some(format!("{e:#}"));
                }
            });
            emit(Event::step("text"));
            // everything spoken still has to get through the recognizers before the labeller stops
            drop(to_asr);
            for r in recognizers {
                let _ = r.join();
            }
            let _ = utt_tx.send(Heard::End);
            saved?;
            result
        })
    }

    fn translate_live(&self, id: &str, rx: Receiver<Job>, emit: &(dyn Fn(Event) + Sync)) {
        let tr = match self.translator() {
            Ok(t) => t,
            Err(e) => {
                log::error!("translation: {e:#}");
                let reason = format!("{e:#}");
                self.store.update_live(id, |m| m.problem = Some(reason.clone()));
                emit(Event::Problem { reason });
                return;
            }
        };
        let mut queue: std::collections::VecDeque<(usize, u32, Lang, String)> = Default::default();
        let mut partial: Option<(usize, Lang, String)> = None;
        let mut recent: Vec<String> = vec![];
        let mut tried = std::collections::HashSet::new();
        let mut open = true;
        while open || !queue.is_empty() {
            let mut take = |j: Job, partial: &mut Option<(usize, Lang, String)>| match j {
                Job::Final { track, id, lang, text } => {
                    if partial.as_ref().is_some_and(|p| p.0 == track) {
                        *partial = None;
                    }
                    queue.push_back((track, id, lang, text));
                }
                Job::Partial { track, lang, text } => *partial = Some((track, lang, text)),
                Job::Clear { track } => {
                    if partial.as_ref().is_some_and(|p| p.0 == track) {
                        *partial = None;
                    }
                }
            };
            if open && partial.is_none() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(j) => take(j, &mut partial),
                    Err(RecvTimeoutError::Disconnected) => open = false,
                    Err(_) => {}
                }
            }
            while let Ok(j) = rx.try_recv() {
                take(j, &mut partial);
            }
            // finished sentences first; the live line only when there is time
            let to = |lang| self.store.read(id, |m| m.translate_to(lang)).flatten();
            let next = queue.pop_front().or_else(|| {
                // said before the target changed; the newest first, which is what is being read
                let missing = |s: &&Segment| s.translation.is_none() && !tried.contains(&s.id);
                let find = |m: &Meeting| {
                    let s = m.segments.iter().rev().filter(missing).find(|s| m.translate_to(s.lang).is_some())?;
                    Some((s.track, s.id, s.lang, s.text.clone()))
                };
                self.store.read(id, find).flatten().filter(|_| open && partial.is_none())
            });
            if let Some((_, seg, lang, text)) = next {
                let done = self.store.read(id, |m| m.segments.iter().any(|s| s.id == seg && s.translation.is_some()));
                if done == Some(true) {
                    continue;
                }
                if to(lang).is_some() {
                    tried.insert(seg);
                }
                match to(lang).map(|to| tr.translate(&text, to, &recent)).transpose() {
                    Ok(None) => {}
                    Ok(Some(t)) => {
                        self.store.update_live(id, |m| {
                            if let Some(s) = m.segments.iter_mut().find(|s| s.id == seg) {
                                s.translation = Some(t.clone());
                            }
                        });
                        emit(Event::Translation { id: seg, text: t });
                    }
                    Err(e) => log::warn!("translation: {e:#}"),
                }
                recent.push(text);
                if recent.len() > 2 {
                    recent.remove(0);
                }
            } else if let Some((track, lang, text)) = partial.take()
                && text.split(' ').count() >= 3
                && let Some(to) = to(lang)
                && let Ok(t) = tr.translate(&text, to, &[])
            {
                emit(Event::PartialTranslation { track, text: t });
            }
        }
    }

    /// Turns the raw recording into its final form. Also used for recordings a crash left behind.
    pub fn finish(self: &Arc<Self>, id: &str) {
        let emit = |e: Event| (self.emit)(id, e);
        let mut turn = self.finishing.try_lock();
        if turn.is_none() {
            emit(Event::step("waiting"));
        }
        while turn.is_none() && self.go_on(id).is_ok() {
            turn = self.finishing.try_lock_for(Duration::from_millis(200));
        }
        if self.closing.load(Ordering::Relaxed) {
            return;
        }
        let files = self.store.read(id, imported).unwrap_or_default();
        let result = self.finish_steps(id, &emit);
        // on Android they are copies made for this
        if cfg!(target_os = "android") && !self.closing.load(Ordering::Relaxed) {
            for f in files {
                let _ = std::fs::remove_file(f);
            }
        }
        if self.dropped.lock().remove(id) {
            if let Err(e) = self.store.remove(id) {
                log::error!("remove {id}: {e:#}");
            }
            return emit(Event::Gone);
        }
        match result {
            Ok(()) => emit(Event::Ready),
            // done again from the beginning at the next start
            Err(_) if self.closing.load(Ordering::Relaxed) => {}
            Err(e) => {
                log::error!("finish {id}: {e:#}");
                let reason = format!("{e:#}");
                let _ = self.store.update(id, |m| {
                    m.status = Status::Ready;
                    m.problem = Some(reason.clone());
                });
                emit(Event::Failed { reason });
            }
        }
    }

    pub fn resume_unfinished(self: &Arc<Self>) {
        let e = self.clone();
        std::thread::spawn(move || {
            for id in e.store.unfinished() {
                if !e.active().contains(&id) {
                    e.finish(&id);
                }
            }
        });
    }

    fn finish_steps(&self, id: &str, emit: &dyn Fn(Event)) -> Result<()> {
        let dir = self.store.dir(id).context("recording not found")?;
        let mut m = self.store.get(id).context("recording not found")?;
        self.go_on(id)?;
        let files = imported(&m);
        let new = !files.is_empty() && m.duration == 0.0;
        let mut turns = None;
        if new {
            turns = self.listen(&mut m, &dir, &files, emit).inspect_err(|_| {
                // unlike a recording's, they can be made again, and the disk may be full because of them
                for f in ["data/mix.wav", "data/0.wav"] {
                    let _ = std::fs::remove_file(dir.join(f));
                }
            })?;
        }
        // after a crash the journal knows more than the last save
        m.recover(Journal::read(&dir));
        let mix = dir.join("data/mix.wav");
        if m.duration == 0.0 && let Ok(r) = hound::WavReader::open(&mix) {
            m.duration = r.duration() as f32 / HI as f32;
        }

        if !new {
            emit(Event::step("text"));
        }
        // a file was read this way to begin with
        if !new && let Err(e) = self.reread(&mut m, &dir, emit) {
            log::warn!("reading again: {e:#}");
        }
        self.go_on(id)?;
        emit(Event::step("speakers"));
        if let Err(e) = self.label(&mut m, &dir, turns) {
            log::warn!("full diarization: {e:#}");
        }
        self.go_on(id)?;
        // names given while this ran must not be lost
        let mut m = self.store.update(id, |now| {
            let named = std::mem::take(&mut now.speakers);
            now.segments = m.segments;
            now.duration = m.duration;
            now.speakers = m.speakers;
            for s in &mut now.speakers {
                if let Some(o) = named.iter().find(|o| o.key == s.key) {
                    s.name = o.name.clone();
                }
            }
        })?;

        // saved with their final speakers, and sometimes cut in two: the journal must not bring the old ones back
        let _ = std::fs::remove_file(dir.join(Journal::FILE));

        if m.kind == Kind::Translate && m.segments.iter().any(|s| s.translation.is_none() && m.translate_to(s.lang).is_some()) && self.can_translate() {
            emit(Event::step("translation"));
            // without translations the recording is still worth finishing
            let tr = self.translator().inspect_err(|e| m.problem = Some(format!("{e:#}"))).ok();
            let problem = m.problem.clone();
            if let Some(tr) = tr {
                let todo: Vec<(usize, Lang)> = (m.segments.iter().enumerate())
                    .filter_map(|(i, s)| Some((i, translate_to(m.target, s.lang).filter(|_| s.translation.is_none())?)))
                    .collect();
                let one = |&(i, to): &(usize, Lang), done: &AtomicUsize| {
                    self.go_on(id).ok()?;
                    let before: Vec<String> = m.segments[i.saturating_sub(2)..i].iter().map(|s| s.text.clone()).collect();
                    let x = tr.translate(&m.segments[i].text, to, &before).ok();
                    done.fetch_add(1, Ordering::Relaxed);
                    Some(x)
                };
                let mut found = vec![];
                in_order(&todo, translate::AT_ONCE, one, |done, new| {
                    emit(Event::Progress { step: "translation", done: Some(done as f32 / todo.len() as f32) });
                    found.extend(new);
                });
                self.go_on(id)?;
                for ((i, _), x) in todo.iter().zip(found) {
                    m.segments[*i].translation = x;
                }
            }
            let segments = std::mem::take(&mut m.segments);
            self.store.update(id, |now| {
                now.segments = segments;
                now.problem = problem;
            })?;
        }

        let ui = *self.ui.lock();
        if mix.exists() {
            match peaks(&mix, 1200) {
                Ok(p) => drop(self.store.update(id, |m| m.peaks = p)?),
                Err(e) => log::warn!("waveform: {e:#}"),
            }
            emit(Event::step("audio"));
            let out = dir.join(export::names(ui, m.kind).0);
            // stopped at once: there is nothing to encode
            if m.duration > 0.0 && hound::WavReader::open(&mix).is_ok_and(|r| r.duration() > 0) {
                to_m4a(&mix, &out).context("the audio file could not be created")?;
            }
        }
        emit(Event::step("documents"));
        self.store.update(id, |m| m.status = Status::Ready)?;
        self.write_documents(id)?;
        // only now that everything exists
        for f in std::fs::read_dir(dir.join("data"))?.flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "wav" || e == "jsonl") {
                let _ = std::fs::remove_file(p);
            }
        }
        // the title may have been changed while recording
        self.store.rename_folder(id);
        Ok(())
    }

    /// Does for files what `record` does for devices: the raw audio, and everything that is said in it.
    fn listen(&self, m: &mut Meeting, dir: &Path, files: &[PathBuf], emit: &dyn Fn(Event)) -> Result<Turns> {
        emit(Event::step("read"));
        let mut mix = Wav::create(&dir.join("data/mix.wav"), HI)?;
        let mut raw = Wav::create(&dir.join("data/0.wav"), SR)?;
        let mut down = Decimator::default();
        let (mut buf, mut total) = (vec![], 0);
        for (i, file) in files.iter().enumerate() {
            let mut r = Reader::open(file)?;
            if i > 0 {
                // a sentence does not go on in the next file
                buf.resize(HI, 0.0);
            }
            let mut more = true;
            while more {
                self.go_on(&m.id)?;
                while more && buf.len() < HI {
                    more = r.next(&mut buf)?;
                }
                if !more {
                    buf.resize(buf.len().next_multiple_of(3), 0.0);
                }
                let x: Vec<f32> = buf.drain(..buf.len() / 3 * 3).collect();
                total += x.len();
                mix.write(&x).and_then(|_| raw.write(&down.run(&x))).context("the recording could not be written to disk")?;
            }
        }
        mix.finish().and(raw.finish()).context("the recording could not be written to disk")?;

        let asr = self.asr().context("speech models")?;
        let audio = Arc::new(read_wav(&dir.join("data/0.wav"))?);
        m.segments.clear();
        // On the GPU, so it costs little to do at the same time. Nothing waits for it when the user cancels.
        let turns = (FAST != ExecutionMode::Cpu).then(|| {
            let (audio, models) = (audio.clone(), self.paths.models.join("speakrs"));
            std::thread::spawn(move || {
                let mut d = Diarizer::open(&models)?;
                ensure!(d.fast, "no GPU, so they wait for the processor");
                d.run(&audio)
            })
        });
        let over = || self.go_on(&m.id).is_err();
        let tell = |done: f32| emit(Event::Progress { step: "listen", done: Some(done) });
        // finding the language takes a small part of the time
        const FIRST: f32 = 0.2;
        let parts = match m.lang {
            Some(lang) => Some(vec![Stretch { start: 0.0, end: audio.len() as f32 / SR as f32, lang }]),
            None => asr.languages(&audio, &over, &|done| tell(done * FIRST)),
        };
        let before = if m.lang.is_none() { FIRST } else { 0.0 };
        let mut segments: Vec<Segment> = vec![];
        let read = parts.and_then(|parts| {
            asr.reread(&audio, parts, m.lang.is_none(), &m.terms, &over, &mut |done, all| {
                tell(before + done * (1.0 - before));
                for (lang, words) in &all[segments.len().min(all.len())..] {
                    let s = Segment::from_words(segments.len() as u32 + 1, 0, *lang, None, words.clone());
                    segments.push(s.clone());
                    self.store.update_live(&m.id, |now| now.segments.push(s.clone()));
                    emit(Event::Segment { segment: s });
                }
            })
        });
        let Some(read) = read else {
            self.go_on(&m.id)?;
            bail!("listening stopped");
        };
        m.segments = read.into_iter().enumerate().map(|(i, (lang, words))| Segment::from_words(i as u32 + 1, 0, lang, None, words)).collect();
        m.duration = total as f32 / HI as f32;
        self.store.update(&m.id, |now| {
            now.segments = m.segments.clone();
            now.duration = m.duration;
        })?;
        Ok(turns)
    }

    /// Final words from a second look at each track. Speakers and translations of what did not change are kept.
    fn reread(&self, m: &mut Meeting, dir: &Path, emit: &dyn Fn(Event)) -> Result<()> {
        let asr = self.asr()?;
        let mut next_id = m.segments.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        for track in 0..m.sources.len() {
            let mut heard: Vec<&Segment> = m.segments.iter().filter(|s| s.track == track).collect();
            if heard.is_empty() {
                continue;
            }
            heard.sort_by(|a, b| a.start.total_cmp(&b.start));
            let audio = read_wav(&dir.join(format!("data/{track}.wav")))?;
            let spans: Vec<_> = heard.iter().map(|s| (s.start, s.end, s.lang)).collect();
            let parts = stretches(&spans, audio.len() as f32 / SR as f32);
            let over = || self.go_on(&m.id).is_err();
            let mut progress = |done, _: &[_]| emit(Event::Progress { step: "text", done: Some(done) });
            let Some(read) = asr.reread(&audio, parts, m.lang.is_none(), &m.terms, &over, &mut progress) else { return Ok(()) };
            let count = |i: &mut dyn Iterator<Item = usize>| i.sum::<usize>();
            let (was, now) = (count(&mut heard.iter().map(|s| s.words.len())), count(&mut read.iter().map(|r| r.1.len())));
            if now * 10 < was * 6 {
                log::warn!("track {track}: only {now} of {was} words the second time, keeping the first");
                continue;
            }
            let mut new = vec![];
            for (lang, words) in read {
                let mut s = Segment::from_words(next_id, track, lang, None, words);
                next_id += 1;
                let shared = |o: &&&Segment| ((o.end.min(s.end) - o.start.max(s.start)) * 1000.0) as i32;
                let old = heard.iter().filter(|o| shared(o) > 0).max_by_key(shared);
                s.speaker = old.and_then(|o| o.speaker.clone());
                s.translation = old.filter(|o| o.text == s.text).and_then(|o| o.translation.clone());
                new.push(s);
            }
            m.segments.retain(|s| s.track != track);
            m.segments.extend(new);
        }
        m.segments.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(())
    }

    /// Final speakers from a full pass over each track.
    fn label(&self, m: &mut Meeting, dir: &Path, ready: Turns) -> Result<()> {
        let ready = ready.and_then(|t| t.join().ok()?.inspect_err(|e| log::warn!("speakers while reading: {e:#}")).ok());
        let mut ready = ready.map(|t| vec![Ok(t)]).unwrap_or_default().into_iter();
        let mut d = None;
        let mut next_id = m.segments.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let mut out = vec![];
        for track in 0..m.sources.len() {
            let (mine, rest): (Vec<Segment>, Vec<Segment>) =
                std::mem::take(&mut m.segments).into_iter().partition(|s| s.track == track);
            m.segments = rest;
            let find = || {
                if d.is_none() {
                    d = Some(Diarizer::open(&self.paths.models.join("speakrs"))?);
                }
                d.as_mut().unwrap().run(&read_wav(&dir.join(format!("data/{track}.wav")))?)
            };
            let turns = match ready.next().unwrap_or_else(find) {
                Ok(t) if !t.is_empty() && !mine.is_empty() => t,
                r => {
                    if let Err(e) = r {
                        log::warn!("track {track}: {e:#}");
                    }
                    out.extend(mine);
                    continue;
                }
            };
            let number = |s: &Segment| s.speaker.as_ref()?.split('-').nth(1)?.parse::<usize>().ok();
            let old: Vec<(f32, f32, usize)> =
                mine.iter().filter_map(|s| number(s).map(|n| (s.start, s.end, n))).collect();
            let mut next = old.iter().map(|o| o.2 + 1).max().unwrap_or(0);
            let map = rename(&turns, &old, &mut next);
            for s in mine {
                let runs = split(s.words.clone(), &turns);
                let key = |w: Option<usize>| w.map(|w| format!("{track}-{}", map[&w])).or(s.speaker.clone());
                if runs.len() <= 1 {
                    let speaker = key(runs.first().and_then(|r| r.0));
                    out.push(Segment { speaker, ..s });
                    continue;
                }
                for (w, words) in runs {
                    out.push(Segment::from_words(next_id, track, s.lang, key(w), words));
                    next_id += 1;
                }
            }
        }
        out.sort_by(|a, b| a.start.total_cmp(&b.start));
        m.segments = out;
        m.tidy_speakers();
        Ok(())
    }

    pub fn is_writing(&self, id: &str) -> bool {
        self.writing.lock().contains_key(id)
    }

    pub fn cancel_summary(&self, id: &str) {
        if let Some(c) = self.writing.lock().get(id) {
            c.store(true, Ordering::Relaxed);
        }
    }

    /// Writes the summary in the background. Does nothing when one is already being written.
    pub fn summarize(self: &Arc<Self>, id: &str, llm: Llm, ask: Ask) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut w = self.writing.lock();
            if w.contains_key(id) {
                return;
            }
            w.insert(id.into(), cancel.clone());
        }
        let (e, id) = (self.clone(), id.to_string());
        let (holding, held) = bounded(1);
        std::thread::spawn(move || {
            let _awake = crate::awake::Awake::hold();
            let _ = holding.send(());
            (e.emit)(&id, Event::Writing { text: String::new() });
            let r = e.write_summary(&id, llm, &ask, &cancel);
            e.writing.lock().remove(&id);
            let cancelled = cancel.load(Ordering::Relaxed);
            let problem = r.err().filter(|_| !cancelled).map(|err| format!("{err:#}"));
            if let Some(p) = &problem {
                log::error!("summary {id}: {p}");
            }
            (e.emit)(&id, Event::Summary { problem });
        });
        // the recording that just ended lets go after this; Android would not let the app start working again
        let _ = held.recv();
    }

    fn write_summary(&self, id: &str, mut llm: Llm, ask: &Ask, cancel: &AtomicBool) -> Result<()> {
        let m = self.store.get(id).context("recording not found")?;
        if m.segments.is_empty() {
            bail!("there is nothing to summarize");
        }
        // one local model at a time: two would not fit in most graphics cards
        let _turn = (llm.provider == Provider::Local).then(|| self.local.lock());
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        // kept until the summary is done
        let _server = if llm.provider == Provider::Local {
            let (_, file) = self.paths.summary_models.iter().find(|m| m.0 == llm.model).context("no model selected")?;
            self.intact(file, cancel)?;
            let s = llama::Server::start(&self.paths.llama, &file.path, LOCAL_CONTEXT, 1, cancel)?;
            llm.base_url = format!("{}/v1", s.url);
            llm.key = s.key.clone();
            llm.model = "local".into();
            Some(s)
        } else {
            None
        };
        let q = summary::Request { template: &ask.template, lang: ask.lang.unwrap_or_else(|| m.main_lang()), extra: &ask.extra };
        let mut text = String::new();
        let mut told = Instant::now();
        let (title, body) = summary::write(&llm, &m, &q, cancel, &mut |d| {
            text += d;
            if told.elapsed() >= Duration::from_millis(120) {
                told = Instant::now();
                (self.emit)(id, Event::Writing { text: text.clone() });
            }
        })?;
        let was = self.store.get(id).context("recording not found")?.title;
        let m = self.store.update(id, |m| {
            m.summary = Some(body);
            m.template = Some(ask.template.clone());
            if m.untitled && let Some(t) = title {
                m.title = t;
                m.untitled = false;
            }
        })?;
        if m.title != was {
            self.store.rename_folder(id);
        }
        self.write_documents(id)
    }

    pub fn set_title(&self, id: &str, title: &str) -> Result<Meeting> {
        let title = title.trim();
        if title.is_empty() {
            return self.store.get(id).context("recording not found");
        }
        let m = self.store.update(id, |m| {
            m.title = title.into();
            m.untitled = false;
        })?;
        // files are open while recording and finishing; the folder follows afterwards
        if m.status == Status::Ready {
            self.store.rename_folder(id);
        }
        self.write_documents(id)?;
        Ok(m)
    }

    /// An empty name goes back to the default one.
    pub fn name_speaker(&self, id: &str, key: &str, name: &str) -> Result<Meeting> {
        let name = Some(name.trim()).filter(|n| !n.is_empty()).map(String::from);
        let m = self.store.update(id, |m| {
            if let Some(s) = m.speakers.iter_mut().find(|s| s.key == key) {
                s.name = name;
            }
        })?;
        self.write_documents(id)?;
        Ok(m)
    }

    /// Gives everything `from` said to `to`.
    pub fn merge_speakers(&self, id: &str, from: &str, to: &str) -> Result<Meeting> {
        self.edit(id, |m| {
            for s in m.segments.iter_mut().filter(|s| s.speaker.as_deref() == Some(from)) {
                s.speaker = Some(to.into());
            }
            m.tidy_speakers();
        })
    }

    /// `to`: another speaker's key, or None for somebody not in the list yet.
    pub fn move_segment(&self, id: &str, segment: u32, to: Option<&str>) -> Result<Meeting> {
        self.edit(id, |m| {
            let Some(i) = m.segments.iter().position(|s| s.id == segment) else { return };
            let track = m.segments[i].track;
            let key = to.map(String::from).unwrap_or_else(|| {
                let n = m.speakers.iter().filter_map(|s| s.key.split('-').nth(1)?.parse::<usize>().ok()).max();
                format!("{track}-{}", n.map_or(0, |n| n + 1))
            });
            m.segments[i].speaker = Some(key);
            m.tidy_speakers();
        })
    }

    pub fn edit_segment(&self, id: &str, segment: u32, text: &str, translation: Option<&str>) -> Result<Meeting> {
        self.edit(id, |m| {
            let Some(s) = m.segments.iter_mut().find(|s| s.id == segment) else { return };
            if s.text != text.trim() {
                s.text = text.trim().into();
                // their times no longer fit the text
                s.words.clear();
            }
            s.translation = translation.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        })
    }

    pub fn edit_summary(&self, id: &str, text: &str) -> Result<Meeting> {
        self.edit(id, |m| m.summary = Some(text.trim().to_string()).filter(|t| !t.is_empty()))
    }

    fn edit(&self, id: &str, f: impl FnOnce(&mut Meeting)) -> Result<Meeting> {
        if self.store.get(id).context("recording not found")?.status != Status::Ready {
            bail!("the recording is still being processed");
        }
        let m = self.store.update(id, f)?;
        self.write_documents(id)?;
        Ok(m)
    }

    pub fn trash(&self, id: &str) -> Result<()> {
        if self.is_writing(id) || self.store.get(id).is_some_and(|m| m.status != Status::Ready) {
            bail!("the recording is still being processed");
        }
        self.store.trash(id)
    }

    /// Whether any summary is being written.
    pub fn is_busy(&self) -> bool {
        !self.writing.lock().is_empty()
    }

    /// Transcript and summary documents, rewritten after every change.
    pub fn write_documents(&self, id: &str) -> Result<()> {
        let (m, dir) = self.store.get(id).zip(self.store.dir(id)).context("recording not found")?;
        if m.status != Status::Ready {
            return Ok(());
        }
        let _one = self.documents.lock();
        let ui = *self.ui.lock();
        let (_, transcript, summary) = export::names(ui, m.kind);
        if !m.segments.is_empty() {
            export::transcript_docx(&m, ui, &dir.join(transcript))?;
        }
        if m.summary.is_some() {
            export::summary_docx(&m, ui, &dir.join(summary))?;
        }
        Ok(())
    }

    /// The finished audio file, under whichever language's name it was saved.
    /// If it could not be made, the raw recording.
    pub fn audio_file(&self, id: &str) -> Option<PathBuf> {
        let dir = self.store.dir(id)?;
        [Lang::Vi, Lang::En].iter().map(|l| dir.join(export::names(*l, Kind::Meeting).0)).chain([dir.join("data/mix.wav")]).find(|p| p.is_file())
    }
}

/// `usual`: the title when nobody gave one. The summary may replace it.
fn new_meeting(s: &Start, usual: &str, status: Status, started: i64) -> Meeting {
    let title = s.title.trim();
    Meeting {
        id: format!("{:x}", chrono::Utc::now().timestamp_micros()),
        title: if title.is_empty() { usual } else { title }.to_string(),
        untitled: title.is_empty(),
        kind: s.kind,
        status,
        started,
        duration: 0.0,
        lang: s.lang,
        sources: s.sources.clone(),
        off: vec![],
        target: s.target,
        terms: s.terms.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
        speakers: vec![],
        segments: vec![],
        peaks: vec![],
        summary: None,
        template: None,
        problem: None,
    }
}

/// The files this came from, if it was added and not recorded.
fn imported(m: &Meeting) -> Vec<PathBuf> {
    match &m.sources[..] {
        [Source::Import { path, more }] => std::iter::once(path).chain(more).cloned().collect(),
        _ => vec![],
    }
}

/// In seconds, when the file says so. Fails when there is nothing to hear in it.
fn length(file: &Path) -> Result<Option<f32>> {
    let mut r = Reader::open(file)?;
    let mut start = vec![];
    while start.is_empty() {
        if !r.next(&mut start)? {
            bail!("the file has no sound");
        }
    }
    Ok(r.secs)
}

enum Heard {
    Utterance(usize, Utterance),
    Full { track: usize, turns: Vec<crate::diar::Turn>, until: f32 },
    End,
}

enum Job {
    Final { track: usize, id: u32, lang: Lang, text: String },
    Partial { track: usize, lang: Lang, text: String },
    Clear { track: usize },
}

/// Keeps the sum of tracks inside the file's range without hard clipping.
fn soft(x: f32) -> f32 {
    if x.abs() <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) / 0.2).tanh()) }
}
